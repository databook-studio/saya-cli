//! Recorded transcripts of the round-5 extensions: first-run setup and the
//! hooks in the session details. Replayed against the engine like the others.

use std::sync::Arc;

use saya_config::MemoryKeyStore;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_probe_tests::probe_rig;
use super::setup_tests::real;
use super::test_client::{Client, run};
use super::transcript_tests::{Keep, check, normalised_keeping, without_database_capabilities};

/// The transcript with the rig's own paths named by placeholders and the
/// catalogue-driven model lists left out.
pub(super) fn recorded(client: &Client, rig: &Rig) -> Value {
    let keep = Keep {
        setup: true,
        ..Keep::default()
    };
    let text = normalised_keeping(client, "no-session", &rig.folder, keep)
        .to_string()
        .replace(&rig.root.display().to_string(), "<root>");
    let mut transcript = without_database_capabilities(serde_json::from_str(&text).unwrap());
    for entry in transcript.as_array_mut().unwrap() {
        if let Some(rows) = entry["frame"].pointer_mut("/result/providers") {
            for row in rows.as_array_mut().unwrap() {
                if row.get("models").is_some() {
                    row["models"] = json!("<elided>");
                }
                row["defaultModel"] = json!("<elided>");
            }
        }
    }
    transcript
}

#[tokio::test]
async fn setup_transcript_is_stable() {
    let rig = Rig::new("r5-setup", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"openai\"\nmodel = \"old\"\n",
    );
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, transcript) = run(real(&rig, &[], &keys), async |client| {
        client.initialize().await;
        client.call("_saya/setup/status", json!({})).await;
        client.call("_saya/setup/providers", json!({})).await;
        let plan = json!({"provider": "anthropic", "model": "claude-x", "keyName": "mine"});
        let planned = client.call("_saya/setup/plan", plan).await;
        let id = planned["result"]["planId"].clone();
        client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        client.call("_saya/setup/status", json!({})).await;
        let refused = json!({"provider": "openai", "model": "m", "keyName": "has space"});
        client.call("_saya/setup/plan", refused).await;
        recorded(client, &rig)
    })
    .await;
    check("r5_setup", &transcript);
}

#[tokio::test]
async fn setup_probe_transcript_is_stable() {
    let rig = probe_rig(
        "r5-probe",
        vec![crate::commands::coding::parent_turn_provider::Reply::Text(
            "pong",
        )],
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        client.call("_saya/setup/probe", json!({})).await;
        recorded(client, &rig)
    })
    .await;
    check("r5_setup_probe", &transcript);
}

#[tokio::test]
async fn hooks_transcript_is_stable() {
    let rig = Rig::new("r5-hooks", vec![]);
    rig.write_config(
        "config.toml",
        "[[hooks.pre_tool_use]]\nmatcher = \"shell\"\ncommand = \"./check.sh\"\n\n\
         [[hooks.stop]]\ncommand = [\"notify\", \"done\"]\n",
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let opened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        client
            .call("_saya/sessionDetails", json!({"sessionId": id}))
            .await;
        let keep = Keep {
            setup: true,
            details: true,
            ..Keep::default()
        };
        let mut shown = normalised_keeping(client, &id, &rig.folder, keep);
        // Only the hooks are under test: the rest of the details follow the machine.
        for entry in shown.as_array_mut().unwrap() {
            if let Some(result) = entry["frame"]["result"].as_object_mut()
                && result.contains_key("instructionFiles")
            {
                result.retain(|key, _| key == "hooks");
            }
        }
        without_database_capabilities(shown)
    })
    .await;
    check("r5_hooks", &transcript);
}
