//! Recorded transcripts of round 7a: model profiles and phase roles in the
//! setup, and the session's per-phase models. Replayed against the engine like
//! the others; the endpoints are scripted providers on loopback, so the
//! frames name profiles and models, never an address.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::phase_models_tests::{ROLES, fleet, open};
use super::r5_transcript_tests::recorded;
use super::setup_tests::real;
use super::test_client::run;
use super::transcript_tests::{Keep, check, normalised_keeping, without_database_capabilities};

#[tokio::test]
async fn setup_profiles_transcript_is_stable() {
    let rig = Rig::new("r7-profiles", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"ollama\"\nmodel = \"m\"\n\n\
         [[ai.endpoints]]\nname = \"planner\"\nprovider = \"anthropic\"\nmodel = \"deep\"\n\
         api_key = { keyring = \"planner-key\" }\ndescription = \"deep planning\"\n\n\
         [[ai.endpoints]]\nname = \"fast\"\nprovider = \"ollama\"\nmodel = \"tiny\"\n\n\
         [ai.roles]\nplan = \"planner\"\n",
    );
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("planner-key", "tkey-27182818").unwrap();
    let (_, transcript) = run(real(&rig, &[], &keys), async |client| {
        client.initialize().await;
        client.call("_saya/setup/profiles", json!({})).await;
        let params = json!({"profiles": {"upsert": [
            {"name": "builder", "provider": "openai", "model": "gpt-x", "keyName": "openai"}]},
            "roles": {"build": "builder", "side": "fast"}});
        let planned = client.call("_saya/setup/plan", params).await;
        let id = planned["result"]["planId"].clone();
        client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        client.call("_saya/setup/profiles", json!({})).await;
        let ghost = json!({"roles": {"plan": "ghost"}});
        client.call("_saya/setup/plan", ghost).await;
        let named = json!({"profiles": {"remove": ["planner"]}});
        client.call("_saya/setup/plan", named).await;
        recorded(client, &rig)
    })
    .await;
    check("r7_setup_profiles", &transcript);
}

#[tokio::test]
async fn phase_models_transcript_is_stable() {
    let fleet = fleet("r7-phase", ROLES);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, transcript) = run(real(&fleet.main, &[], &keys), async |client| {
        let id = open(client, &fleet.main).await;
        let call = json!({"sessionId": id});
        client.call("_saya/session/phaseModels", call).await;
        let plan = json!({"sessionId": id, "modeId": "plan"});
        client.call("session/set_mode", plan).await;
        let choose = json!({"sessionId": id, "phase": "plan", "profile": "sider"});
        client.call("_saya/session/setPhaseModel", choose).await;
        let unusable = json!({"sessionId": id, "phase": "build", "profile": "nokey"});
        client.call("_saya/session/setPhaseModel", unusable).await;
        let ask = json!({"sessionId": id, "modeId": "ask"});
        client.call("session/set_mode", ask).await;
        client
            .call("_saya/session/phaseModels", json!({"sessionId": id}))
            .await;
        client.notes_until(6).await;
        let keep = Keep {
            choices: true,
            setup: true,
            title: true,
            ..Keep::default()
        };
        let mut transcript = normalised_keeping(client, &id, &fleet.main.folder, keep);
        elide_catalogue(&mut transcript);
        without_database_capabilities(transcript)
    })
    .await;
    check("r7_phase_models", &transcript);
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
                }
            }
        }
    }
}
