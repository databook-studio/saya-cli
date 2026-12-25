//! Web search from a host: status, plan, apply and test. A key is only ever
//! named; no value crosses the protocol in either direction.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::{config, real};
use super::test_client::{Client, run};

const KEY: &str = "brave-value-that-must-never-be-shown-123456";

async fn calls(rig: &Rig, calls: Vec<(&str, Value)>) -> Vec<Value> {
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("web_search.brave", KEY).unwrap();
    let (_, answers) = run(real(rig, &[], &keys), async |client: &mut Client| {
        let mut answers = Vec::new();
        for (method, mut params) in calls.clone() {
            // "$" stands for the plan the call before this one made.
            if params["planId"] == "$" {
                params["planId"] = answers
                    .last()
                    .map(|last: &Value| last["result"]["planId"].clone())
                    .unwrap();
            }
            answers.push(client.call(method, params).await);
        }
        answers
    })
    .await;
    let all = format!("{answers:?}{}", config(rig));
    assert!(!all.contains(KEY), "a key value left the store: {all}");
    answers
}

fn plan(web_search: Value) -> (&'static str, Value) {
    ("_saya/setup/plan", json!({ "webSearch": web_search }))
}

const APPLY: &str = "_saya/setup/apply";
const STATUS: &str = "_saya/setup/status";
const BEFORE: &str = "# mine\n[ai]\nprovider = \"ollama\"\nmodel = \"m\"\n";

#[tokio::test]
async fn brave_is_planned_applied_and_then_reported_without_its_key() {
    let rig = Rig::new("web-brave", vec![]);
    rig.write_config("config.toml", BEFORE);
    let got = calls(
        &rig,
        vec![
            (STATUS, json!({})),
            plan(json!({"provider": "brave", "keyName": "web_search.brave"})),
            (APPLY, json!({"planId": "$"})),
            (STATUS, json!({})),
        ],
    )
    .await;
    assert_eq!(got[0]["result"].get("webSearch"), None, "{}", got[0]);
    let rows = got[1]["result"]["changes"].as_array().unwrap();
    assert!(
        rows.iter()
            .any(|row| row["path"] == "web_search.provider" && row["after"] == "brave"),
        "{rows:?}"
    );
    assert!(got[2]["result"]["written"].is_array(), "{}", got[2]);
    assert_eq!(
        got[3]["result"]["webSearch"],
        json!({
            "provider": "brave",
            "endpoint": "https://api.search.brave.com/res/v1/web/search",
            "host": "api.search.brave.com",
            "reach": "internet",
            "key": {"kind": "keyring", "name": "web_search.brave",
                    "ownKey": true, "resolves": true},
            "layer": "user",
            "editable": true,
        })
    );
    assert!(config(&rig).starts_with(BEFORE), "{}", config(&rig));
}

#[tokio::test]
async fn searxng_drops_the_key_and_removing_clears_the_table() {
    let rig = Rig::new("web-searxng", vec![]);
    rig.write_config(
        "config.toml",
        "[web_search]\nprovider = \"brave\"\nendpoint = \"https://a.example.com/s\"\napi_key = { keyring = \"gone\" }\n",
    );
    let got = calls(
        &rig,
        vec![
            (STATUS, json!({})),
            plan(json!({"provider": "searxng", "endpoint": "https://s.example.com/search"})),
            (APPLY, json!({"planId": "$"})),
            (STATUS, json!({})),
        ],
    )
    .await;
    assert_eq!(got[0]["result"]["webSearch"]["key"]["resolves"], false);
    assert_eq!(got[3]["result"]["webSearch"]["provider"], "searxng");
    assert_eq!(got[3]["result"]["webSearch"].get("key"), None);
    assert!(!config(&rig).contains("api_key"), "{}", config(&rig));

    let got = calls(
        &rig,
        vec![
            plan(json!({"remove": true})),
            (APPLY, json!({"planId": "$"})),
            (STATUS, json!({})),
        ],
    )
    .await;
    assert_eq!(got[2]["result"].get("webSearch"), None, "{}", got[2]);
    assert!(!config(&rig).contains("provider ="), "{}", config(&rig));
}

#[tokio::test]
async fn a_plan_that_could_not_work_is_refused() {
    let rig = Rig::new("web-refused", vec![]);
    for web_search in [
        json!({}),
        json!({"provider": "other"}),
        json!({"provider": "brave"}),
        json!({"provider": "searxng"}),
        json!({"provider": "searxng", "endpoint": "http://s.example.com/search"}),
        json!({"provider": "searxng", "endpoint": "https://user:pw@s.example.com/"}),
        json!({"provider": "searxng", "endpoint": "https://s.example.com/", "keyName": "k"}),
        json!({"provider": "brave", "keyName": "sk-0123456789abcdefghijklmnopqrstuvwxyz"}),
        json!({"provider": "brave", "apiKey": "sk-0123456789abcdefghijklmnopqrstuvwxyz"}),
        json!({"remove": true, "provider": "brave"}),
    ] {
        let got = calls(&rig, vec![plan(web_search.clone())]).await;
        assert!(got[0]["error"]["code"].is_i64(), "{web_search}: {}", got[0]);
        assert!(
            !got[0].to_string().contains("0123456789abcdef"),
            "{}",
            got[0]
        );
    }
}

#[tokio::test]
async fn a_table_a_stronger_layer_decides_is_shown_and_not_edited() {
    let rig = Rig::new("web-layer", vec![]);
    let explicit = rig.root.join("explicit.toml");
    std::fs::write(
        &explicit,
        "[web_search]\nprovider = \"searxng\"\nendpoint = \"https://s.example.com/search?key=in-the-query\"\n",
    )
    .unwrap();
    let keys = Arc::new(MemoryKeyStore::new());
    let mut settings = real(&rig, &[], &keys);
    let home = settings.config_home.clone();
    settings.runtime = Arc::new(move |cwd| {
        let options = crate::GlobalOptions {
            config: Some(explicit.clone()),
            // Without it the file's table is ignored: a project cannot turn
            // search on.
            trust_project_config: true,
            ..Default::default()
        };
        crate::load_with_sources(&options, cwd, &home, Default::default())
            .map_err(|error| error.to_string())
    });
    let (_, (status, planned)) = run(settings, async |client: &mut Client| {
        let status = client.call(STATUS, json!({})).await;
        let planned = client
            .call("_saya/setup/plan", json!({"webSearch": {"remove": true}}))
            .await;
        (status, planned)
    })
    .await;
    let shown = &status["result"]["webSearch"];
    assert_eq!(shown["editable"], false, "{status}");
    assert_eq!(shown["endpoint"], "https://s.example.com/search");
    assert!(
        planned["error"]["message"]
            .as_str()
            .unwrap()
            .contains("web_search"),
        "{planned}"
    );
}

#[tokio::test]
async fn a_test_says_why_it_failed_and_initialize_offers_it() {
    let rig = Rig::new("web-test", vec![]);
    let got = calls(
        &rig,
        vec![
            ("initialize", json!({"protocolVersion": 1})),
            ("_saya/websearch/test", json!({})),
            // A loopback address is refused by the search egress itself.
            plan(json!({"provider": "searxng", "endpoint": "https://127.0.0.1:1/search"})),
            ("_saya/websearch/test", json!({"planId": "$"})),
            ("_saya/websearch/test", json!({"planId": "plan-99"})),
        ],
    )
    .await;
    let setup = &got[0]["result"]["agentCapabilities"]["_meta"]["saya"]["setup"];
    assert_eq!(
        setup["webSearch"],
        json!({"providers": ["searxng", "brave"], "test": true})
    );
    assert_eq!(got[1]["result"]["ok"], false, "{}", got[1]);
    assert!(
        got[1]["result"]["error"]
            .as_str()
            .unwrap()
            .contains("no search service")
    );
    assert_eq!(got[3]["result"]["ok"], false, "{}", got[3]);
    assert!(got[3]["result"]["error"].is_string());
    assert!(got[4]["error"]["code"].is_i64(), "{}", got[4]);
    assert_eq!(config(&rig), "", "a test writes nothing");
}
