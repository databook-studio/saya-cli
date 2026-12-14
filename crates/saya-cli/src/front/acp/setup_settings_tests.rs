//! `_saya/setup/settings`: the allowlisted `[ai]` paths, each with its value
//! and the layer that wins, and which of them a host may edit.

use std::sync::Arc;

use saya_config::MemoryKeyStore;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::real;
use super::test_client::run;

pub(super) const PATHS: [&str; 17] = [
    "ai.small_model",
    "ai.temperature",
    "ai.max_output_tokens",
    "ai.context_window_tokens",
    "ai.accepts_images",
    "ai.price_input_per_mtok",
    "ai.price_output_per_mtok",
    "ai.price_cached_input_per_mtok",
    "ai.api",
    "ai.timeout_seconds",
    "ai.request_timeout_seconds",
    "ai.reasoning_effort",
    "ai.show_thinking",
    "ai.compaction",
    "ai.compaction_trigger_percent",
    "ai.allow_data_sharing",
    "ai.app_attribution",
];

async fn settings(rig: &Rig, env: &[(&str, &str)]) -> Value {
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, answer) = run(real(rig, env, &keys), async |client| {
        client.call("_saya/setup/settings", json!({})).await
    })
    .await;
    answer
}

fn row<'a>(answer: &'a Value, path: &str) -> &'a Value {
    answer["result"]["values"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["path"] == path))
        .unwrap_or_else(|| panic!("no {path} in {answer}"))
}

#[tokio::test]
async fn settings_lists_exactly_the_allowlist_with_defaults_first() {
    let rig = Rig::new("set-list", vec![]);
    let answer = settings(&rig, &[]).await;
    let paths: Vec<&str> = answer["result"]["values"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|row| row["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, PATHS, "{answer}");
    let thinking = row(&answer, "ai.show_thinking");
    assert_eq!(thinking["value"], false);
    assert_eq!(thinking["layer"], "default");
    assert_eq!(thinking["editable"], true);
    assert_eq!(row(&answer, "ai.small_model")["value"], Value::Null);
    assert_eq!(row(&answer, "ai.compaction")["value"], "auto");
    assert_eq!(row(&answer, "ai.app_attribution")["value"], true);
}

#[tokio::test]
async fn a_user_file_value_shows_its_layer_and_a_stronger_layer_locks_it() {
    let rig = Rig::new("set-layers", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\ntemperature = 0.3\nsmall_model = \"tiny\"\nprice_input_per_mtok = 2.5\n\
         max_output_tokens = 4096\ncompaction = \"manual\"\n",
    );
    let answer = settings(&rig, &[("SAYA_COMPACTION", "off")]).await;
    let temperature = row(&answer, "ai.temperature");
    assert_eq!(temperature["value"], 0.3, "{answer}");
    assert_eq!(temperature["layer"], "user");
    assert_eq!(temperature["editable"], true);
    assert_eq!(row(&answer, "ai.small_model")["value"], "tiny");
    assert_eq!(row(&answer, "ai.price_input_per_mtok")["value"], 2.5);
    assert_eq!(row(&answer, "ai.max_output_tokens")["value"], 4096);
    let compaction = row(&answer, "ai.compaction");
    assert_eq!(compaction["value"], "off", "{answer}");
    assert_eq!(compaction["layer"], "env");
    assert_eq!(compaction["editable"], false);
}
