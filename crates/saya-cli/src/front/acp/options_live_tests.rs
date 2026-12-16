//! The `model` option beside Send: the session provider's live list with
//! what the listing states of each model, the same list for the next session
//! (cached), a live name accepted, and the effort control that follows the
//! listing's own reasoning fact.

use serde_json::{Value, json};

use crate::commands::coding::parent_turn_provider::Reply;
use crate::front::acp::fixture::{MODEL, Rig};
use crate::front::acp::test_client::{Client, run};

/// A two-model listing in the OpenRouter spelling: one reasoning model with a
/// window and a price, one plain model that states neither.
const LISTING: &str = r#"{"data":[
 {"id":"acme/alpha","context_length":200000,
  "supported_parameters":["tools","reasoning"],
  "pricing":{"prompt":"0.000001","completion":"0.000004"}},
 {"id":"acme/beta","supported_parameters":["tools"]}]}"#;

pub(super) fn option<'a>(options: &'a Value, id: &str) -> Option<&'a Value> {
    options.as_array()?.iter().find(|option| option["id"] == id)
}

pub(super) fn values(option: &Value) -> Vec<String> {
    option["options"]
        .as_array()
        .unwrap_or_else(|| panic!("{option}"))
        .iter()
        .map(|row| row["value"].as_str().unwrap().to_owned())
        .collect()
}

async fn open(client: &mut Client, rig: &Rig) -> (String, Value) {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
    (id, opened)
}

/// The options of the first `config_option_update` whose model list holds
/// `name`: the live list arrives after the session opens.
async fn options_with(client: &mut Client, name: &str) -> Value {
    let wait = std::time::Duration::from_secs(5);
    tokio::time::timeout(wait, options_with_inner(client, name))
        .await
        .unwrap_or_else(|_| panic!("no config_option_update listed {name}"))
}

async fn options_with_inner(client: &mut Client, name: &str) -> Value {
    let mut seen = 0;
    loop {
        let notes = client.notes_until(seen + 1).await.to_vec();
        for note in &notes[seen..] {
            let update = &note["params"]["update"];
            if update["sessionUpdate"] != "config_option_update" {
                continue;
            }
            let options = update["configOptions"].clone();
            let listed = option(&options, "model").map(values).unwrap_or_default();
            if listed.iter().any(|value| value == name) {
                return options;
            }
        }
        seen = notes.len();
    }
}

async fn set(client: &mut Client, id: &str, config: &str, value: &str) -> Value {
    let params = json!({"sessionId": id, "configId": config, "value": value});
    client.call("session/set_config_option", params).await
}

#[tokio::test]
async fn the_model_option_lists_the_live_models_current_first_with_their_facts() {
    let rig = Rig::new("live-list", vec![]);
    rig.provider.serve_models(LISTING);
    let (_, options) = run(rig.settings("coding"), async |client| {
        open(client, &rig).await;
        options_with(client, "acme/alpha").await
    })
    .await;
    let model = option(&options, "model").unwrap();
    assert_eq!(values(model), [MODEL, "acme/alpha", "acme/beta"], "{model}");
    let rows = model["options"].as_array().unwrap();
    assert_eq!(
        rows[1]["_meta"]["saya"],
        json!({"contextWindow": 200000, "reasoning": true, "priceIn": 1.0, "priceOut": 4.0}),
        "{model}"
    );
    assert_eq!(
        rows[2]["_meta"]["saya"],
        json!({"reasoning": false}),
        "a fact the listing does not state is left out: {model}"
    );
}

#[tokio::test]
async fn a_listing_longer_than_the_cap_is_cut_with_the_current_model_kept() {
    let rig = Rig::new("live-cap", vec![]);
    let rows: Vec<Value> = (0..150)
        .map(|n| json!({"id": format!("m/{n:03}")}))
        .collect();
    rig.provider
        .serve_models(&json!({"data": rows}).to_string());
    let (_, options) = run(rig.settings("coding"), async |client| {
        open(client, &rig).await;
        options_with(client, "m/000").await
    })
    .await;
    let listed = values(option(&options, "model").unwrap());
    assert_eq!(listed.len(), 100, "{listed:?}");
    assert_eq!(listed[0], MODEL);
}

#[tokio::test]
async fn a_live_model_is_accepted_and_the_next_session_has_the_cached_list() {
    let rig = Rig::new("live-set", vec![Reply::Text("on the live model")]);
    rig.provider.serve_models(LISTING);
    let (_, (answer, second)) = run(rig.settings("coding"), async |client| {
        let (id, _) = open(client, &rig).await;
        options_with(client, "acme/beta").await;
        let answer = set(client, &id, "model", "acme/beta").await;
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "hi"}]});
        client.call("session/prompt", prompt).await;
        let (_, second) = open(client, &rig).await;
        (answer, second)
    })
    .await;
    let model = option(&answer["result"]["configOptions"], "model").unwrap();
    assert_eq!(model["currentValue"], "acme/beta", "{answer}");
    let bodies = rig.provider.bodies();
    assert!(bodies.last().unwrap().contains("\"model\":\"acme/beta\""));
    let listed = values(option(&second["result"]["configOptions"], "model").unwrap());
    assert!(listed.contains(&"acme/alpha".to_owned()), "{second}");
}

#[tokio::test]
async fn effort_follows_the_listing_and_is_withdrawn_when_the_model_changes() {
    let rig = Rig::new("live-effort", vec![]);
    rig.provider.serve_models(LISTING);
    let (_, (reasoning, plain, refused)) = run(rig.settings("coding"), async |client| {
        let (id, opened) = open(client, &rig).await;
        assert!(option(&opened["result"]["configOptions"], "effort").is_none());
        options_with(client, "acme/alpha").await;
        let reasoning = set(client, &id, "model", "acme/alpha").await;
        let effort = set(client, &id, "effort", "low").await;
        assert_eq!(
            option(&effort["result"]["configOptions"], "effort").unwrap()["currentValue"],
            "low"
        );
        let plain = set(client, &id, "model", "acme/beta").await;
        let refused = set(client, &id, "effort", "high").await;
        (reasoning, plain, refused)
    })
    .await;
    assert!(option(&reasoning["result"]["configOptions"], "effort").is_some());
    assert!(option(&plain["result"]["configOptions"], "effort").is_none());
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
}

#[tokio::test]
async fn the_model_picker_is_advertised() {
    let (_, answer) = run(
        crate::front::acp::test_client::bare_settings(),
        async |client| client.initialize().await,
    )
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"];
    assert_eq!(caps["modelPicker"], json!({"version": 1}), "{answer}");
}
