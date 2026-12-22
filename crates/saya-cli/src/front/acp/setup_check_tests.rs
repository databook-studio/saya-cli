//! `_saya/setup/check`: one minimal request for a candidate that is built in
//! memory. Nothing is written, the key is resolved inside the engine, and the
//! outcome carries a code a host can act on.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::{config, real};
use super::test_client::run;
use crate::chat::pick::fake_endpoint::{json as reply, serve};
use crate::commands::coding::parent_turn_provider::Reply;

const KEY: &str = "tkey-7f3a9c1d";

async fn check(rig: &Rig, keys: &Arc<MemoryKeyStore>, env: &[(&str, &str)], p: Value) -> Value {
    let (_, answer) = run(real(rig, env, keys), async |client| {
        client.call("_saya/setup/check", p).await
    })
    .await;
    answer
}

fn candidate(base: &str) -> Value {
    json!({"provider": "openai_compatible", "model": "m", "baseUrl": base})
}

fn refused(status: &str) -> Vec<u8> {
    reply(status, "{\"error\":\"nope\"}")
}

#[tokio::test]
async fn a_candidate_that_answers_is_ok_and_nothing_is_written() {
    let rig = Rig::new("check-ok", vec![Reply::Text("pong")]);
    let keys = Arc::new(MemoryKeyStore::new());
    let answer = check(&rig, &keys, &[], candidate(&rig.provider.endpoint)).await;
    assert_eq!(answer["result"]["ok"], true, "{answer}");
    assert_eq!(answer["result"]["code"], "ok", "{answer}");
    assert_eq!(rig.provider.arrived(), 1, "exactly one request");
    let body = rig.provider.bodies().remove(0);
    assert!(body.contains("ping") && !body.contains("tools"), "{body}");
    assert_eq!(config(&rig), "", "a check writes nothing");
}

#[tokio::test]
async fn the_providers_status_becomes_the_code() {
    let cases = [
        ("401 Unauthorized", "auth"),
        ("403 Forbidden", "auth"),
        ("404 Not Found", "endpoint"),
        ("429 Too Many Requests", "rate_limit"),
        ("500 Internal Server Error", "other"),
    ];
    for (status, code) in cases {
        let rig = Rig::new("check-status", vec![]);
        let keys = Arc::new(MemoryKeyStore::new());
        let (base, server) = serve(refused(status), false);
        let answer = check(&rig, &keys, &[], candidate(&base)).await;
        server.join().unwrap();
        assert_eq!(answer["result"]["ok"], false, "{status}: {answer}");
        assert_eq!(answer["result"]["code"], code, "{status}: {answer}");
        let message = answer["result"]["message"].as_str().unwrap();
        assert!(
            !message.contains("nope") && !message.contains('\n'),
            "{message}"
        );
    }
}

#[tokio::test]
async fn a_known_providers_missing_page_is_the_model() {
    let rig = Rig::new("check-model", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let (base, server) = serve(refused("404 Not Found"), false);
    keys.set("openai", KEY).unwrap();
    let p = json!({"provider": "openai", "model": "no-such", "baseUrl": base, "keyName": "openai"});
    let answer = check(&rig, &keys, &[], p).await;
    server.join().unwrap();
    assert_eq!(answer["result"]["code"], "model", "{answer}");
}

#[tokio::test]
async fn an_unreachable_address_is_a_network_failure() {
    let rig = Rig::new("check-network", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let answer = check(&rig, &keys, &[], candidate("http://127.0.0.1:1/v1")).await;
    assert_eq!(answer["result"]["code"], "network", "{answer}");
}

#[tokio::test]
async fn the_named_key_is_resolved_in_the_engine_and_never_echoed() {
    let rig = Rig::new("check-key", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("work-openai", KEY).unwrap();
    let (base, server) = serve(refused("401 Unauthorized"), false);
    let p = json!({"provider": "openai", "model": "m", "baseUrl": base, "keyName": "work-openai"});
    let answer = check(&rig, &keys, &[], p).await;
    let head = server.join().unwrap();
    assert!(head.contains(&format!("bearer {KEY}")), "{head}");
    assert!(!answer.to_string().contains(KEY), "{answer}");
}

#[tokio::test]
async fn the_providers_env_var_is_the_fallback() {
    let rig = Rig::new("check-env", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let (base, server) = serve(refused("401 Unauthorized"), false);
    let p = json!({"provider": "openai", "model": "m", "baseUrl": base});
    let answer = check(&rig, &keys, &[("OPENAI_API_KEY", KEY)], p).await;
    let head = server.join().unwrap();
    assert!(head.contains(&format!("bearer {KEY}")), "{head}");
    assert!(!answer.to_string().contains(KEY), "{answer}");
}

#[tokio::test]
async fn a_provider_that_needs_a_key_and_has_none_sends_nothing() {
    let rig = Rig::new("check-nokey", vec![Reply::Text("pong")]);
    let keys = Arc::new(MemoryKeyStore::new());
    let p = json!({"provider": "openai", "model": "m", "baseUrl": rig.provider.endpoint,
                   "keyName": "absent"});
    let answer = check(&rig, &keys, &[], p).await;
    assert_eq!(answer["result"]["ok"], false, "{answer}");
    assert_eq!(answer["result"]["code"], "auth", "{answer}");
    assert_eq!(rig.provider.arrived(), 0, "no request without a key");
}

#[tokio::test]
async fn a_bad_candidate_is_refused_before_anything_is_sent() {
    let rig = Rig::new("check-bad", vec![Reply::Text("pong")]);
    let keys = Arc::new(MemoryKeyStore::new());
    let secret = "sk-live-0123456789abcdefghijklmnopqrstuv";
    let bad = [
        json!({"model": "m"}),
        json!({"provider": "openai"}),
        json!({"provider": "nope", "model": "m"}),
        json!({"provider": "openai", "model": "m", "keyName": secret}),
        json!({"provider": "openai", "model": "m", "baseUrl": "ftp://x"}),
        json!({"provider": "azure", "model": "m", "cloud": {"auth": "magic"}}),
        json!({"provider": "azure", "model": "m", "cloud": {"unknown_field": "x"}}),
    ];
    for params in bad {
        let answer = check(&rig, &keys, &[], params.clone()).await;
        assert_eq!(answer["error"]["code"], -32602, "{params}: {answer}");
        assert!(!answer.to_string().contains(secret), "{answer}");
    }
    assert_eq!(rig.provider.arrived(), 0);
}
