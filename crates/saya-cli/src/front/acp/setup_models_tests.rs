//! `_saya/setup/models`: live list merged with the catalogue, cached, bounded,
//! and a catalogue answer with a reason when the list cannot be had.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::real;
use super::test_client::run;
use crate::local_models::fake::{Fake, Reply};

const KEY: &str = "tkey-5d2e8b";

fn listing(ids: &[&str]) -> Fake {
    let data: Vec<Value> = ids.iter().map(|id| json!({"id": id})).collect();
    let body = json!({"data": data}).to_string();
    Fake::start(&[("GET /v1/models", Reply::Json(body))])
}

fn compat(fake: &Fake) -> Value {
    json!({"provider": "openai_compatible", "baseUrl": format!("http://127.0.0.1:{}/v1", fake.port)})
}

async fn ask(
    rig: &Rig,
    keys: &Arc<MemoryKeyStore>,
    env: &[(&str, &str)],
    calls: Vec<Value>,
) -> Vec<Value> {
    let (_, answers) = run(real(rig, env, keys), async |client| {
        let mut out = Vec::new();
        for params in calls {
            out.push(client.call("_saya/setup/models", params).await);
        }
        out
    })
    .await;
    answers
}

#[tokio::test]
async fn a_model_that_writes_no_text_is_reported_as_no_chat_model() {
    let rig = Rig::new("models-chat", vec![]);
    let body = json!({"data": [
        {"id": "painter", "architecture": {"output_modalities": ["image"]}},
        {"id": "talker"},
    ]})
    .to_string();
    let fake = Fake::start(&[("GET /v1/models", Reply::Json(body))]);
    let answers = ask(
        &rig,
        &Arc::new(MemoryKeyStore::new()),
        &[],
        vec![compat(&fake)],
    )
    .await;
    let rows = answers[0]["result"]["models"].as_array().unwrap();
    assert_eq!(rows[0]["chat"], false, "{rows:?}");
    assert!(rows[1].get("chat").is_none(), "{rows:?}");
}

#[tokio::test]
async fn a_live_list_is_returned_with_catalogue_facts_by_id() {
    let rig = Rig::new("models-live", vec![]);
    let known = saya_config::models_for(saya_config::AiProvider::Openai, None)[0];
    let fake = listing(&[known.id, "custom-model"]);
    let mut p = compat(&fake);
    p["provider"] = json!("openai");
    let answers = ask(&rig, &Arc::new(MemoryKeyStore::new()), &[], vec![p]).await;
    let result = &answers[0]["result"];
    assert_eq!(result["live"], true, "{result}");
    assert!(
        result["fetchedAt"].as_str().unwrap().contains('T'),
        "{result}"
    );
    let rows = result["models"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r["source"] == "live"));
    assert_eq!(rows[0]["id"], known.id);
    if let Some(window) = known.context_window_tokens {
        assert_eq!(rows[0]["contextWindow"], window, "{result}");
    }
    assert_eq!(rows[1]["id"], "custom-model");
    assert!(rows[1].get("price").is_none() && rows[1].get("tools").is_none());
}

#[tokio::test]
async fn the_second_ask_is_cached_and_refresh_bypasses_it() {
    let rig = Rig::new("models-cache", vec![]);
    let fake = listing(&["a-model"]);
    let p = compat(&fake);
    let mut refresh = p.clone();
    refresh["refresh"] = json!(true);
    let calls = vec![p.clone(), p.clone(), refresh];
    let answers = ask(&rig, &Arc::new(MemoryKeyStore::new()), &[], calls).await;
    assert_eq!(answers[0]["result"], answers[1]["result"]);
    assert_eq!(
        fake.hits(),
        2,
        "the repeat was served from the cache, the refresh was not"
    );
    assert_eq!(answers[2]["result"]["live"], true);
}

#[tokio::test]
async fn the_cache_is_per_address() {
    let rig = Rig::new("models-cache-key", vec![]);
    let (one, two) = (listing(&["one"]), listing(&["two"]));
    let answers = ask(
        &rig,
        &Arc::new(MemoryKeyStore::new()),
        &[],
        vec![compat(&one), compat(&two)],
    )
    .await;
    assert_eq!(answers[0]["result"]["models"][0]["id"], "one");
    assert_eq!(answers[1]["result"]["models"][0]["id"], "two");
}

#[tokio::test]
async fn a_failed_list_falls_back_to_the_catalogue_with_a_reason() {
    let rig = Rig::new("models-fail", vec![]);
    let fake = Fake::start(&[]); // every path is a 404
    let mut p = compat(&fake);
    p["provider"] = json!("openai");
    let answers = ask(&rig, &Arc::new(MemoryKeyStore::new()), &[], vec![p]).await;
    let result = &answers[0]["result"];
    assert_eq!(result["live"], false, "{result}");
    let message = result["message"].as_str().unwrap();
    assert!(
        message.contains("404") && !message.contains('\n'),
        "{message}"
    );
    let rows = result["models"].as_array().unwrap();
    assert!(!rows.is_empty() && rows.iter().all(|r| r["source"] == "catalogue"));
}

#[tokio::test]
async fn a_protocol_with_no_list_answers_from_the_catalogue() {
    let rig = Rig::new("models-none", vec![]);
    let answers = ask(
        &rig,
        &Arc::new(MemoryKeyStore::new()),
        &[],
        vec![json!({"provider": "anthropic"})],
    )
    .await;
    let result = &answers[0]["result"];
    assert_eq!(result["live"], false, "{result}");
    assert!(result["message"].is_string() && !result["models"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn the_rows_are_bounded() {
    let rig = Rig::new("models-bound", vec![]);
    let ids: Vec<String> = (0..700).map(|n| format!("m{n}")).collect();
    let fake = listing(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let answers = ask(
        &rig,
        &Arc::new(MemoryKeyStore::new()),
        &[],
        vec![compat(&fake)],
    )
    .await;
    assert_eq!(
        answers[0]["result"]["models"].as_array().unwrap().len(),
        500
    );
}

#[tokio::test]
async fn the_key_is_resolved_in_the_engine_and_never_echoed() {
    let rig = Rig::new("models-key", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("mine", KEY).unwrap();
    let fake = Fake::start(&[(
        "GET /v1/models",
        Reply::Json(r#"{"data":[{"id":"x"}]}"#.into()),
    )]);
    let mut p = compat(&fake);
    p["keyName"] = json!("mine");
    let answers = ask(&rig, &keys, &[], vec![p]).await;
    assert!(!answers[0].to_string().contains(KEY), "{}", answers[0]);
    assert_eq!(answers[0]["result"]["live"], true);
}

#[tokio::test]
async fn a_bad_request_is_refused() {
    let rig = Rig::new("models-bad", vec![]);
    let secret = "sk-live-0123456789abcdefghijklmnopqrstuv";
    let bad = vec![
        json!({}),
        json!({"provider": "nope"}),
        json!({"provider": "openai", "keyName": secret}),
        json!({"provider": "openai", "baseUrl": "file:///x"}),
    ];
    let answers = ask(&rig, &Arc::new(MemoryKeyStore::new()), &[], bad).await;
    for answer in answers {
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
        assert!(!answer.to_string().contains(secret));
    }
}
