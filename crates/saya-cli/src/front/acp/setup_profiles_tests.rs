//! `_saya/setup/profiles` and `_saya/setup/plan` v3: the model profiles
//! (`[[ai.endpoints]]`) and the phase roles (`[ai.roles]`) of the user file.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::{config, real};
use super::test_client::{Client, run};

pub(super) const POOL: &str = "[ai]\nprovider = \"openai_compatible\"\nmodel = \"main\"\n\n\
[[ai.endpoints]]\nname = \"planner\"\nprovider = \"anthropic\"\nmodel = \"deep\"\n\
api_key = { keyring = \"planner-key\" }\ndescription = \"deep planning\"\n\n\
[[ai.endpoints]]\nname = \"fast\"\nprovider = \"openai_compatible\"\nmodel = \"tiny\"\n\
base_url = \"https://user:secret@gw.example.com/v1\"\napi_key = { env = \"SAYA_TEST_NEVER_SET_KEY\" }\n\n\
[ai.roles]\nplan = \"planner\"\nside = \"fast\"\n";

pub(super) async fn profiles(rig: &Rig, keys: &Arc<MemoryKeyStore>) -> Value {
    let (_, answer) = run(real(rig, &[], keys), async |client: &mut Client| {
        client.call("_saya/setup/profiles", json!({})).await
    })
    .await;
    answer
}

pub(super) async fn plan_apply(rig: &Rig, params: Value) -> (Value, Option<Value>) {
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, both) = run(real(rig, &[], &keys), async |client: &mut Client| {
        let planned = client.call("_saya/setup/plan", params.clone()).await;
        if planned.get("error").is_some() {
            return (planned, None);
        }
        let id = planned["result"]["planId"].clone();
        let applied = client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        (planned, Some(applied))
    })
    .await;
    both
}

#[tokio::test]
async fn profiles_lists_each_endpoint_with_its_layer_usability_and_roles() {
    let rig = Rig::new("prof-list", vec![]);
    rig.write_config("config.toml", POOL);
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("planner-key", "tkey-27182818").unwrap();
    let answer = profiles(&rig, &keys).await;
    let rows = answer["result"]["profiles"].as_array().expect("profiles");
    assert_eq!(rows.len(), 2, "{answer}");
    let by = |name: &str| rows.iter().find(|row| row["name"] == name).expect("row");
    let planner = by("planner");
    assert_eq!(planner["provider"], "anthropic");
    assert_eq!(planner["model"], "deep");
    assert_eq!(planner["description"], "deep planning");
    assert_eq!(planner["keyName"], "planner-key");
    assert_eq!(planner["layer"], "user");
    assert_eq!(planner["editable"], true);
    assert_eq!(planner["usable"], true);
    let fast = by("fast");
    assert_eq!(fast["endpointHost"], "gw.example.com");
    assert_eq!(fast["keyEnvVar"], "SAYA_TEST_NEVER_SET_KEY");
    assert_eq!(fast["usable"], false);
    assert!(
        fast["problem"]
            .as_str()
            .unwrap()
            .contains("SAYA_TEST_NEVER_SET_KEY")
    );
    let roles = &answer["result"]["roles"];
    assert_eq!(
        roles["plan"],
        json!({"profile": "planner", "layer": "user", "editable": true})
    );
    assert_eq!(roles["side"]["profile"], "fast");
    assert!(roles.get("build").is_none());
    let text = answer.to_string();
    assert!(
        !text.contains("tkey-") && !text.contains("secret@"),
        "no key or userinfo crosses"
    );
}

#[tokio::test]
async fn profiles_without_any_declared_is_empty_not_an_error() {
    let rig = Rig::new("prof-none", vec![]);
    let answer = profiles(&rig, &Arc::new(MemoryKeyStore::new())).await;
    assert_eq!(answer["result"]["profiles"], json!([]));
    assert_eq!(answer["result"]["roles"], json!({}));
}

#[tokio::test]
async fn a_v3_plan_upserts_a_profile_and_sets_roles_and_keeps_the_rest() {
    let rig = Rig::new("prof-upsert", vec![]);
    let before = "# mine\n[ai]\nprovider = \"openai_compatible\"\nmodel = \"main\"\n\n[limits]\nsession_cost_usd = 3\n";
    rig.write_config("config.toml", before);
    let params = json!({"profiles": {"upsert": [
        {"name": "planner", "provider": "anthropic", "model": "claude-opus-5",
         "keyName": "anthropic", "description": "deep planning"},
        {"name": "fast", "provider": "ollama", "model": "qwen", "baseUrl": "http://localhost:11434"}]},
        "roles": {"plan": "planner", "side": "fast"}});
    let (planned, applied) = plan_apply(&rig, params).await;
    let rows = planned["result"]["changes"]
        .as_array()
        .expect("changes")
        .clone();
    let paths: Vec<&str> = rows
        .iter()
        .map(|row| row["path"].as_str().unwrap())
        .collect();
    assert!(
        paths.contains(&"ai.endpoints.planner") && paths.contains(&"ai.roles.plan"),
        "{paths:?}"
    );
    assert!(applied.expect("applied")["result"]["written"].is_array());
    let text = config(&rig);
    assert!(text.starts_with("# mine\n"), "{text}");
    assert!(text.contains("[limits]\nsession_cost_usd = 3"), "{text}");
    assert!(text.contains("keyring = \"anthropic\""), "{text}");
    let keys = Arc::new(MemoryKeyStore::new());
    let listed = profiles(&rig, &keys).await;
    assert_eq!(listed["result"]["profiles"].as_array().unwrap().len(), 2);
    assert_eq!(listed["result"]["roles"]["plan"]["profile"], "planner");
}

#[tokio::test]
async fn a_key_provider_without_a_key_name_reads_its_conventional_variable() {
    let rig = Rig::new("prof-env", vec![]);
    let params = json!({"profiles": {"upsert": [
        {"name": "planner", "provider": "anthropic", "model": "claude-opus-5"}]}});
    let (_, applied) = plan_apply(&rig, params).await;
    assert!(applied.expect("applied").get("error").is_none());
    assert!(
        config(&rig).contains("env = \"ANTHROPIC_API_KEY\""),
        "{}",
        config(&rig)
    );
}

#[tokio::test]
async fn a_null_role_removes_it_and_removing_a_named_profile_is_refused() {
    let rig = Rig::new("prof-remove", vec![]);
    rig.write_config("config.toml", POOL);
    let (refused, _) = plan_apply(&rig, json!({"profiles": {"remove": ["planner"]}})).await;
    assert_eq!(refused["error"]["code"], -32002, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("plan"),
        "{refused}"
    );
    let both = json!({"profiles": {"remove": ["planner"]}, "roles": {"plan": null}});
    let (_, applied) = plan_apply(&rig, both).await;
    assert!(applied.expect("applied").get("error").is_none());
    let text = config(&rig);
    assert!(!text.contains("planner") && text.contains("fast"), "{text}");
    assert!(!text.contains("plan ="), "{text}");
}

#[tokio::test]
async fn a_role_naming_an_undeclared_profile_is_refused_with_the_reason() {
    let rig = Rig::new("prof-ghost", vec![]);
    let (refused, _) = plan_apply(&rig, json!({"roles": {"build": "ghost"}})).await;
    assert_eq!(refused["error"]["code"], -32002, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("ghost"),
        "{refused}"
    );
}

#[tokio::test]
async fn a_malformed_profile_request_is_invalid_params() {
    let rig = Rig::new("prof-bad", vec![]);
    for params in [
        json!({"profiles": {"upsert": [{"name": "orchestrator", "provider": "ollama", "model": "m"}]}}),
        json!({"profiles": {"upsert": [{"name": "Not A Name", "provider": "ollama", "model": "m"}]}}),
        json!({"profiles": {"upsert": [{"name": "p", "provider": "azure", "model": "m"}]}}),
        json!({"profiles": {"upsert": [{"name": "p", "provider": "ollama", "model": "m", "keyName": "sk-abcdefghijklmnop"}]}}),
        json!({"profiles": {"upsert": [{"name": "p", "provider": "ollama", "model": "m", "description": "line\nbreak"}]}}),
        json!({"roles": {"triage": "p"}}),
    ] {
        let (answer, _) = plan_apply(&rig, params.clone()).await;
        assert_eq!(answer["error"]["code"], -32602, "{params}: {answer}");
    }
}
