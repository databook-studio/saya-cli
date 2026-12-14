//! `_saya/setup/plan` v2: advanced settings, cloud routes, and a key that is
//! only in the environment.

use std::sync::Arc;

use saya_config::MemoryKeyStore;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::{config, real};
use super::test_client::{Client, run};

async fn plan_with(rig: &Rig, env: &[(&str, &str)], params: Vec<Value>) -> Vec<Value> {
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, answers) = run(real(rig, env, &keys), async |client: &mut Client| {
        let mut answers = Vec::new();
        for params in params.clone() {
            answers.push(client.call("_saya/setup/plan", params).await);
        }
        answers
    })
    .await;
    answers
}

async fn plan_and_apply(rig: &Rig, params: Value) -> (Value, Value) {
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, both) = run(real(rig, &[], &keys), async |client: &mut Client| {
        let planned = client.call("_saya/setup/plan", params.clone()).await;
        let id = planned["result"]["planId"].clone();
        let applied = client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        (planned, applied)
    })
    .await;
    both
}

fn rows(answer: &Value) -> Vec<(String, Option<String>, Option<String>)> {
    answer["result"]["changes"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|row| {
            let text = |key: &str| row.get(key).and_then(Value::as_str).map(str::to_owned);
            (
                row["path"].as_str().unwrap().to_owned(),
                text("before"),
                text("after"),
            )
        })
        .collect()
}

#[tokio::test]
async fn a_settings_only_plan_states_each_change_and_apply_keeps_the_rest() {
    let rig = Rig::new("v2-settings", vec![]);
    let before = "# mine\n[ai]\nprovider = \"openai\"\nmodel = \"m\"\ntemperature = 0.9\n\n[limits]\nsession_cost_usd = 3\n";
    rig.write_config("config.toml", before);
    let params = json!({"settings": {
        "ai.temperature": 0.2, "ai.show_thinking": true, "ai.small_model": "tiny",
        "ai.max_output_tokens": 2048, "ai.compaction": "manual"}});
    let (planned, applied) = plan_and_apply(&rig, params).await;
    let got = rows(&planned);
    assert!(
        got.contains(&(
            "ai.temperature".into(),
            Some("0.9".into()),
            Some("0.2".into())
        )),
        "{planned}"
    );
    assert!(
        got.contains(&("ai.show_thinking".into(), None, Some("true".into()))),
        "{planned}"
    );
    assert!(got.contains(&("ai.max_output_tokens".into(), None, Some("2048".into()))));
    assert!(
        got.iter().all(|(path, ..)| path != "ai.provider"),
        "{planned}"
    );
    assert!(applied["result"]["written"].is_array(), "{applied}");
    let after = config(&rig);
    for kept in [
        "# mine\n",
        "provider = \"openai\"\n",
        "[limits]\nsession_cost_usd = 3\n",
    ] {
        assert!(after.contains(kept), "{kept:?} lost in\n{after}");
    }
    let table: toml::Table = toml::from_str(&after).unwrap();
    assert_eq!(table["ai"]["temperature"].as_float(), Some(0.2));
    assert_eq!(table["ai"]["show_thinking"].as_bool(), Some(true));
    assert_eq!(table["ai"]["small_model"].as_str(), Some("tiny"));
    assert_eq!(table["ai"]["max_output_tokens"].as_integer(), Some(2048));
    assert_eq!(table["ai"]["model"].as_str(), Some("m"));
}

#[tokio::test]
async fn a_null_setting_removes_the_key_so_the_default_returns() {
    let rig = Rig::new("v2-null", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nsmall_model = \"tiny\"\nshow_thinking = true\n",
    );
    let (planned, _) = plan_and_apply(&rig, json!({"settings": {"ai.small_model": null}})).await;
    assert_eq!(
        rows(&planned),
        [("ai.small_model".into(), Some("tiny".into()), None)]
    );
    let after = config(&rig);
    assert!(
        !after.contains("small_model") && after.contains("show_thinking"),
        "{after}"
    );
}

#[tokio::test]
async fn settings_outside_the_allowlist_or_of_the_wrong_type_are_bad_params() {
    let rig = Rig::new("v2-badparams", vec![]);
    let pasted = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789";
    let bad = vec![
        json!({"settings": {"ai.base_url": "https://x.example"}}),
        json!({"settings": {"ai.api_key": "x"}}),
        json!({"settings": {"limits.session_cost_usd": 1}}),
        json!({"settings": {"temperature": 0.1}}),
        json!({"settings": {"ai.temperature": "hot"}}),
        json!({"settings": {"ai.max_output_tokens": 1.5}}),
        json!({"settings": {"ai.show_thinking": "yes"}}),
        json!({"settings": {"ai.small_model": pasted}}),
        json!({"settings": {}}),
        json!({"settings": [1]}),
        json!({}),
    ];
    let answers = plan_with(&rig, &[], bad.clone()).await;
    for (params, answer) in bad.iter().zip(&answers) {
        assert_eq!(answer["error"]["code"], -32602, "{params} -> {answer}");
    }
    assert!(!Value::Array(answers).to_string().contains(pasted));
    assert_eq!(config(&rig), "");
}

#[tokio::test]
async fn a_value_the_config_refuses_or_a_locked_layer_is_refused_with_the_reason() {
    let rig = Rig::new("v2-refused", vec![]);
    let bad = vec![
        json!({"settings": {"ai.compaction_trigger_percent": 150}}),
        json!({"settings": {"ai.compaction": "sometimes"}}),
        json!({"settings": {"ai.price_input_per_mtok": -1}}),
        json!({"settings": {"ai.compaction": "manual"}}),
    ];
    let answers = plan_with(&rig, &[("SAYA_COMPACTION", "off")], bad.clone()).await;
    for (params, answer) in bad.iter().zip(&answers) {
        assert_eq!(answer["error"]["code"], -32002, "{params} -> {answer}");
        assert!(!answer["error"]["message"].as_str().unwrap().is_empty());
    }
    assert!(
        answers[3]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("ai.compaction"),
        "{}",
        answers[3]
    );
    assert_eq!(config(&rig), "");
}

#[tokio::test]
async fn provider_and_model_may_be_omitted_only_when_something_else_changes() {
    let rig = Rig::new("v2-optional", vec![]);
    let answers = plan_with(
        &rig,
        &[],
        vec![
            json!({"provider": "openai", "settings": {"ai.show_thinking": true}}),
            json!({"model": "m", "settings": {"ai.show_thinking": true}}),
        ],
    )
    .await;
    for answer in &answers {
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
    }
}

#[tokio::test]
async fn a_cloud_route_plan_writes_the_ai_cloud_table() {
    let rig = Rig::new("v2-azure", vec![]);
    let params = json!({"provider": "azure", "model": "my-deployment", "keyName": "azure",
        "baseUrl": "https://res.openai.azure.com",
        "cloud": {"api_version": "2024-10-21", "auth": "key"}});
    let (planned, applied) = plan_and_apply(&rig, params).await;
    let got = rows(&planned);
    let paths: Vec<&str> = got.iter().map(|(path, ..)| path.as_str()).collect();
    for want in [
        "ai.provider",
        "ai.base_url",
        "ai.cloud.api_version",
        "ai.cloud.auth",
    ] {
        assert!(paths.contains(&want), "{want} in {paths:?}");
    }
    assert!(applied["result"]["written"].is_array(), "{applied}");
    let table: toml::Table = toml::from_str(&config(&rig)).unwrap();
    assert_eq!(table["ai"]["provider"].as_str(), Some("azure"));
    assert_eq!(
        table["ai"]["cloud"]["api_version"].as_str(),
        Some("2024-10-21")
    );
    assert_eq!(table["ai"]["api_key"]["keyring"].as_str(), Some("azure"));
}

#[tokio::test]
async fn the_azure_endpoint_may_travel_as_cloud_base_url() {
    let rig = Rig::new("v2-azure-alias", vec![]);
    let params = json!({"provider": "azure", "model": "d", "keyName": "azure",
        "cloud": {"baseUrl": "https://res.openai.azure.com"}});
    let (planned, _) = plan_and_apply(&rig, params).await;
    assert!(
        rows(&planned).contains(&(
            "ai.base_url".into(),
            None,
            Some("https://res.openai.azure.com".into())
        )),
        "{planned}"
    );
}

#[tokio::test]
async fn bedrock_and_vertex_plans_need_their_required_fields() {
    let rig = Rig::new("v2-cloud-req", vec![]);
    let good = json!({"provider": "bedrock", "model": "m", "cloud": {"region": "us-east-1"}});
    let (planned, _) = plan_and_apply(&rig, good).await;
    assert!(
        rows(&planned)
            .iter()
            .any(|(path, ..)| path == "ai.cloud.region"),
        "{planned}"
    );
    let rig = Rig::new("v2-cloud-bad", vec![]);
    let missing =
        vec![json!({"provider": "vertex", "model": "m", "cloud": {"location": "us-central1"}})];
    let answers = plan_with(&rig, &[], missing).await;
    assert_eq!(answers[0]["error"]["code"], -32002, "{}", answers[0]);
    let invalid = vec![
        json!({"provider": "vertex", "model": "m"}),
        json!({"provider": "openai", "model": "m", "keyName": "k", "cloud": {"region": "x"}}),
        json!({"provider": "bedrock", "model": "m", "cloud": {"project": "p"}}),
        json!({"provider": "bedrock", "model": "m", "cloud": {"credentials_env": "sk-live-abc"}}),
        json!({"cloud": {"region": "us-east-1"}}),
    ];
    let answers = plan_with(&rig, &[], invalid.clone()).await;
    for (params, answer) in invalid.iter().zip(&answers) {
        assert_eq!(answer["error"]["code"], -32602, "{params} -> {answer}");
    }
}

#[tokio::test]
async fn a_key_provider_without_a_key_name_uses_its_environment_variable() {
    let rig = Rig::new("v2-envkey", vec![]);
    let params = json!({"provider": "anthropic", "model": "claude-x"});
    let (planned, _) = plan_and_apply(&rig, params).await;
    let got = rows(&planned);
    assert!(
        got.contains(&(
            "ai.api_key".into(),
            None,
            Some("{ env = \"ANTHROPIC_API_KEY\" }".into())
        )),
        "{planned}"
    );
    let table: toml::Table = toml::from_str(&config(&rig)).unwrap();
    assert_eq!(
        table["ai"]["api_key"]["env"].as_str(),
        Some("ANTHROPIC_API_KEY")
    );
}
