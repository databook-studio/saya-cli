//! Recorded transcripts of the round-6 setup methods: the live model list, the
//! local runtimes and the candidate check, each against a fake loopback
//! endpoint. Replayed against the engine like the others.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::r5_transcript_tests::recorded;
use super::setup_tests::real;
use super::test_client::run;
use super::transcript_tests::check;
use crate::chat::pick::fake_endpoint::{json as reply, serve};
use crate::local_models::fake::{Fake, Reply};

/// Ports and moments follow the run: placeholders.
fn stable(mut transcript: Value, port: u16) -> Value {
    let text = transcript.to_string().replace(&port.to_string(), "<port>");
    transcript = serde_json::from_str(&text).unwrap();
    for entry in transcript.as_array_mut().unwrap() {
        // A catalogue list follows the catalogue, not the engine's wire.
        if entry["frame"].pointer("/result/live") == Some(&json!(false)) {
            entry["frame"]["result"]["models"] = json!("<elided>");
        }
        for key in ["fetchedAt", "checkedAt"] {
            if let Some(slot) = entry["frame"].pointer_mut(&format!("/result/{key}")) {
                *slot = json!("<time>");
            }
        }
    }
    transcript
}

#[tokio::test]
async fn setup_models_transcript_is_stable() {
    let rig = Rig::new("r6-models", vec![]);
    let body = r#"{"data":[{"id":"alpha","context_length":32000},{"id":"beta"}]}"#;
    let fake = Fake::start(&[("GET /v1/models", Reply::Json(body.into()))]);
    let base = format!("http://127.0.0.1:{}/v1", fake.port);
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("mine", "tkey-31415926").unwrap();
    let (_, transcript) = run(real(&rig, &[], &keys), async |client| {
        client.initialize().await;
        let p = json!({"provider": "openai_compatible", "baseUrl": base, "keyName": "mine"});
        client.call("_saya/setup/models", p).await;
        let none = json!({"provider": "anthropic"});
        client.call("_saya/setup/models", none).await;
        client
            .call("_saya/setup/models", json!({"provider": "nope"}))
            .await;
        recorded(client, &rig)
    })
    .await;
    check("r6_setup_models", &stable(transcript, fake.port));
}

#[tokio::test]
async fn setup_local_transcript_is_stable() {
    let rig = Rig::new("r6-local", vec![]);
    let tags = r#"{"models":[{"name":"qwen3:8b"}]}"#;
    let fake = Fake::start(&[
        ("GET /api/tags", Reply::Json(tags.into())),
        (
            "POST /api/show",
            Reply::Json(r#"{"capabilities":["tools"]}"#.into()),
        ),
    ]);
    let base = format!("http://127.0.0.1:{}", fake.port);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, transcript) = run(real(&rig, &[], &keys), async |client| {
        client.initialize().await;
        client
            .call("_saya/setup/local", json!({"hosts": [base]}))
            .await;
        client
            .call(
                "_saya/setup/local",
                json!({"hosts": ["http://example.com"]}),
            )
            .await;
        let mut shown = recorded(client, &rig);
        // Whatever else runs on this machine is not under test.
        for entry in shown.as_array_mut().unwrap() {
            if let Some(rows) = entry["frame"].pointer_mut("/result/runtimes") {
                let ours = |row: &Value| row["baseUrl"].as_str().is_some_and(|u| u.contains(&base));
                rows.as_array_mut().unwrap().retain(ours);
            }
        }
        shown
    })
    .await;
    check("r6_setup_local", &stable(transcript, fake.port));
}

#[tokio::test]
async fn setup_check_transcript_is_stable() {
    let rig = Rig::new(
        "r6-check",
        vec![crate::commands::coding::parent_turn_provider::Reply::Text(
            "pong",
        )],
    );
    let (refused, server) = serve(reply("401 Unauthorized", "{}"), false);
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("mine", "tkey-27182818").unwrap();
    let port = refused
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let (_, transcript) = run(real(&rig, &[], &keys), async |client| {
        client.initialize().await;
        let ok = json!({"provider": "openai_compatible", "model": "m", "baseUrl": rig.provider.endpoint});
        client.call("_saya/setup/check", ok).await;
        let bad = json!({"provider": "openai", "model": "m", "baseUrl": refused, "keyName": "mine"});
        client.call("_saya/setup/check", bad).await;
        let nokey = json!({"provider": "groq", "model": "m", "keyName": "absent"});
        client.call("_saya/setup/check", nokey).await;
        client.call("_saya/setup/check", json!({"provider": "azure", "model": "m", "cloud": {"auth": "magic"}})).await;
        recorded(client, &rig)
    })
    .await;
    server.join().unwrap();
    let port_of_provider: u16 = rig
        .provider
        .endpoint
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    check(
        "r6_setup_check",
        &stable(stable(transcript, port), port_of_provider),
    );
}
