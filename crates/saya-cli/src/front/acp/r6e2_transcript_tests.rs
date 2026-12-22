//! Recorded transcripts of round 6's second half: the advanced settings, plan
//! v2 (settings, a cloud route, a key held in the environment) and the session
//! provider switch. Replayed against the engine like the others.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::r5_transcript_tests::recorded;
use super::setup_tests::real;
use super::test_client::run;
use super::transcript_tests::{Keep, check, normalised_keeping, without_database_capabilities};

#[tokio::test]
async fn setup_settings_transcript_is_stable() {
    let rig = Rig::new("r6e2-settings", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\ntemperature = 0.3\nsmall_model = \"tiny\"\n",
    );
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, transcript) = run(
        real(&rig, &[("SAYA_COMPACTION", "off")], &keys),
        async |client| {
            client.initialize().await;
            client.call("_saya/setup/settings", json!({})).await;
            let params = json!({"settings": {"ai.temperature": 0.2, "ai.small_model": null}});
            let planned = client.call("_saya/setup/plan", params).await;
            let id = planned["result"]["planId"].clone();
            client
                .call("_saya/setup/apply", json!({"planId": id}))
                .await;
            let locked = json!({"settings": {"ai.compaction": "manual"}});
            client.call("_saya/setup/plan", locked).await;
            client.call("_saya/setup/settings", json!({})).await;
            recorded(client, &rig)
        },
    )
    .await;
    check("r6_setup_settings", &transcript);
}

#[tokio::test]
async fn setup_plan_v2_transcript_is_stable() {
    let rig = Rig::new("r6e2-plan", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, transcript) = run(real(&rig, &[], &keys), async |client| {
        client.initialize().await;
        let azure = json!({"provider": "azure", "model": "my-deployment", "keyName": "azure",
            "cloud": {"baseUrl": "https://res.openai.azure.com", "api_version": "2024-10-21"}});
        client.call("_saya/setup/plan", azure).await;
        let env_only = json!({"provider": "anthropic", "model": "claude-x"});
        client.call("_saya/setup/plan", env_only).await;
        let vertex =
            json!({"provider": "vertex", "model": "m", "cloud": {"location": "us-central1"}});
        client.call("_saya/setup/plan", vertex).await;
        let bad = json!({"settings": {"ai.compaction_trigger_percent": 150}});
        client.call("_saya/setup/plan", bad).await;
        let other = json!({"settings": {"ai.base_url": "https://x.example"}});
        client.call("_saya/setup/plan", other).await;
        recorded(client, &rig)
    })
    .await;
    check("r6_setup_plan_v2", &transcript);
}

#[tokio::test]
async fn provider_option_transcript_is_stable() {
    let rig = Rig::new("r6e2-provider", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("anthropic", "tkey-31415926").unwrap();
    let (_, transcript) = run(real(&rig, &[], &keys), async |client| {
        client.initialize().await;
        let opened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        let set = json!({"sessionId": id, "configId": "provider", "value": "anthropic"});
        client.call("session/set_config_option", set).await;
        let unusable = json!({"sessionId": id, "configId": "provider", "value": "gemini"});
        client.call("session/set_config_option", unusable).await;
        client.notes_until(2).await;
        let keep = Keep {
            choices: true,
            ..Keep::default()
        };
        let mut transcript = normalised_keeping(client, &id, &rig.folder, keep);
        elide_catalogue(&mut transcript);
        without_database_capabilities(transcript)
    })
    .await;
    check("r6_provider_option", &transcript);
}

/// The model lists follow the catalogue, not the engine's wire.
fn elide_catalogue(transcript: &mut Value) {
    for entry in transcript.as_array_mut().unwrap() {
        for pointer in ["/result/configOptions", "/params/update/configOptions"] {
            let Some(options) = entry["frame"]
                .pointer_mut(pointer)
                .and_then(Value::as_array_mut)
            else {
                continue;
            };
            for option in options {
                if option["id"] == "model" {
                    option["options"] = json!("<elided>");
                    option["currentValue"] = json!("<elided>");
                }
            }
        }
    }
}
