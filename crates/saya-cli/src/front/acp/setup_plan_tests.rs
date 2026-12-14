//! `_saya/setup/plan` and `_saya/setup/apply`: the exact change, the refusals,
//! and the stale-plan guard.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::{config, real};
use super::test_client::{Client, run};

async fn plan(client: &mut Client, params: Value) -> Value {
    client.call("_saya/setup/plan", params).await
}

fn anthropic(model: &str) -> Value {
    json!({"provider": "anthropic", "model": model, "keyName": "mine"})
}

#[tokio::test]
async fn a_plan_states_the_exact_change_and_writes_nothing() {
    let rig = Rig::new("setup-plan", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, answer) = run(real(&rig, &[], &keys), async |client| {
        plan(client, anthropic("claude-x")).await
    })
    .await;
    let result = &answer["result"];
    assert!(
        result["planId"].as_str().unwrap().starts_with("plan-"),
        "{answer}"
    );
    assert_eq!(result["created"], true, "{answer}");
    let rows = result["changes"].as_array().unwrap();
    let paths: Vec<&str> = rows
        .iter()
        .map(|row| row["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["ai.provider", "ai.model", "ai.api_key"], "{answer}");
    assert_eq!(rows[2]["after"], "{ keyring = \"mine\" }", "{answer}");
    assert_eq!(config(&rig), "", "planning writes nothing");
}

#[tokio::test]
async fn a_plan_refuses_what_it_cannot_write_without_echoing_the_value() {
    let rig = Rig::new("setup-refused", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let pasted = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789";
    let bad = [
        json!({"provider": "nope", "model": "m", "keyName": "k"}),
        json!({"provider": "azure", "model": "m", "keyName": "k"}),
        json!({"model": "m", "keyName": "k"}),
        json!({"provider": "openai", "keyName": "k"}),
        json!({"provider": "openai", "model": "m", "keyName": "has space"}),
        json!({"provider": "openai", "model": "m", "keyName": pasted}),
        json!({"provider": "openai", "model": 7, "keyName": "k"}),
        json!({"provider": "openai_compatible", "model": "m"}),
        json!({"provider": "openai_compatible", "model": "m", "baseUrl": "https://u:p4ss@h.example/v1"}),
        json!({"provider": "openai_compatible", "model": "m", "baseUrl": "ftp://h.example"}),
    ];
    let (_, answers) = run(real(&rig, &[], &keys), async |client| {
        let mut answers = Vec::new();
        for params in bad.clone() {
            answers.push(plan(client, params).await);
        }
        answers
    })
    .await;
    for (params, answer) in bad.iter().zip(&answers) {
        assert_eq!(answer["error"]["code"], -32602, "{params} -> {answer}");
    }
    let text = Value::Array(answers).to_string();
    assert!(!text.contains(pasted) && !text.contains("p4ss"), "{text}");
}

#[tokio::test]
async fn apply_writes_exactly_the_planned_change_and_keeps_the_rest() {
    let rig = Rig::new("setup-apply", vec![]);
    let before = "# mine\n[limits]\nsession_cost_usd = 3\n\n[ai]\nprovider = \"openai\"\nmodel = \"old\"\n\
                  small_model = \"tiny\"\n";
    rig.write_config("config.toml", before);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, (planned, applied)) = run(real(&rig, &[], &keys), async |client| {
        let planned = plan(client, anthropic("claude-x")).await;
        let id = planned["result"]["planId"].clone();
        let applied = client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        (planned, applied)
    })
    .await;
    let path = rig.root.join("config/config.toml");
    assert_eq!(
        applied["result"]["written"],
        json!([path]),
        "{planned} {applied}"
    );
    let after = config(&rig);
    for kept in [
        "# mine\n",
        "[limits]\nsession_cost_usd = 3\n",
        "small_model = \"tiny\"\n",
    ] {
        assert!(after.contains(kept), "{kept:?} lost in\n{after}");
    }
    let table: toml::Table = toml::from_str(&after).unwrap();
    assert_eq!(table["ai"]["provider"].as_str(), Some("anthropic"));
    assert_eq!(table["ai"]["model"].as_str(), Some("claude-x"));
    assert_eq!(table["ai"]["api_key"]["keyring"].as_str(), Some("mine"));
    let left: Vec<_> = std::fs::read_dir(rig.root.join("config"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["config.toml"], "no marker or backup is left");
    assert!(keys.get("mine").is_err(), "no key was stored by the engine");
}

#[tokio::test]
async fn apply_refuses_a_plan_whose_file_changed_since() {
    let rig = Rig::new("setup-stale", vec![]);
    rig.write_config("config.toml", "[ai]\nmodel = \"a\"\n");
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, (stale, again)) = run(real(&rig, &[], &keys), async |client| {
        let planned = plan(client, anthropic("claude-x")).await;
        let id = planned["result"]["planId"].clone();
        std::fs::write(
            rig.root.join("config/config.toml"),
            "[ai]\nmodel = \"by hand\"\n",
        )
        .unwrap();
        let stale = client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        let again = client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        (stale, again)
    })
    .await;
    assert_eq!(stale["error"]["code"], -32003, "{stale}");
    assert_eq!(config(&rig), "[ai]\nmodel = \"by hand\"\n");
    assert_eq!(
        again["error"]["code"], -32002,
        "a refused plan is spent: {again}"
    );
}

#[tokio::test]
async fn apply_takes_a_plan_once_and_refuses_unknown_ones() {
    let rig = Rig::new("setup-once", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, (second, unknown, missing)) = run(real(&rig, &[], &keys), async |client| {
        let planned = plan(client, anthropic("claude-x")).await;
        let id = planned["result"]["planId"].clone();
        client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        let second = client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        let unknown = client
            .call("_saya/setup/apply", json!({"planId": "plan-99"}))
            .await;
        let missing = client.call("_saya/setup/apply", json!({})).await;
        (second, unknown, missing)
    })
    .await;
    assert_eq!(second["error"]["code"], -32002, "{second}");
    assert_eq!(unknown["error"]["code"], -32002, "{unknown}");
    assert_eq!(missing["error"]["code"], -32602, "{missing}");
}

#[tokio::test]
async fn an_applied_plan_that_changes_nothing_writes_nothing() {
    let rig = Rig::new("setup-noop", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, (first, second)) = run(real(&rig, &[], &keys), async |client| {
        let planned = plan(client, anthropic("claude-x")).await;
        let id = planned["result"]["planId"].clone();
        client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        let again = plan(client, anthropic("claude-x")).await;
        let id = again["result"]["planId"].clone();
        let applied = client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        (again, applied)
    })
    .await;
    assert_eq!(first["result"]["changes"], json!([]), "{first}");
    assert_eq!(second["result"]["written"], json!([]), "{second}");
}

#[tokio::test]
async fn at_most_four_plans_wait_and_the_oldest_is_forgotten() {
    let rig = Rig::new("setup-cap", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, oldest) = run(real(&rig, &[], &keys), async |client| {
        let first = plan(client, anthropic("m0")).await["result"]["planId"].clone();
        for n in 1..=4 {
            plan(client, anthropic(&format!("m{n}"))).await;
        }
        client
            .call("_saya/setup/apply", json!({"planId": first}))
            .await
    })
    .await;
    assert_eq!(oldest["error"]["code"], -32002, "{oldest}");
}

const NAMES_A_PROFILE: &str = "default_profile = \"x\"\n\n[ai]\nmodel = \"a\"\n";
const PROFILE_X: &str = "[profiles.x]\ntype = \"sqlite\"\npath = \"x.db\"\n";

#[tokio::test]
async fn a_config_naming_a_profile_plans_against_the_sibling_connections() {
    let rig = Rig::new("setup-profile", vec![]);
    rig.write_config("config.toml", NAMES_A_PROFILE);
    rig.write_config("connections.toml", PROFILE_X);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, answer) = run(real(&rig, &[], &keys), async |client| {
        plan(client, anthropic("claude-x")).await
    })
    .await;
    assert!(answer["result"]["planId"].is_string(), "{answer}");
    assert_eq!(config(&rig), NAMES_A_PROFILE, "planning writes nothing");
}

#[tokio::test]
async fn a_config_naming_a_missing_profile_is_still_refused() {
    let rig = Rig::new("setup-profile-missing", vec![]);
    rig.write_config("config.toml", NAMES_A_PROFILE);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, answer) = run(real(&rig, &[], &keys), async |client| {
        plan(client, anthropic("claude-x")).await
    })
    .await;
    let message = answer["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("\"x\" was not found"), "{answer}");
}
