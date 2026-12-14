//! `_saya/setup/local`: runtimes found on loopback, by their own answers.

use std::sync::Arc;

use saya_config::MemoryKeyStore;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::real;
use super::test_client::run;
use crate::local_models::fake::{Fake, Reply};

fn ollama(names: &[&str]) -> Fake {
    let models: Vec<Value> = names.iter().map(|name| json!({"name": name})).collect();
    let tags = json!({"models": models}).to_string();
    Fake::start(&[
        ("GET /api/tags", Reply::Json(tags)),
        (
            "POST /api/show",
            Reply::Json(r#"{"capabilities":["tools"]}"#.into()),
        ),
    ])
}

async fn local(params: Value) -> Value {
    let rig = Rig::new("local", vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, answer) = run(real(&rig, &[], &keys), async |client| {
        client.call("_saya/setup/local", params).await
    })
    .await;
    answer
}

#[tokio::test]
async fn a_named_loopback_runtime_is_found_with_its_models() {
    let fake = ollama(&["qwen3:8b", "gemma:2b"]);
    let base = format!("http://127.0.0.1:{}", fake.port);
    let answer = local(json!({"hosts": [base]})).await;
    let found = answer["result"]["runtimes"].as_array().expect("runtimes");
    let ours: Vec<&Value> = found.iter().filter(|r| r["baseUrl"] == base).collect();
    assert_eq!(ours.len(), 1, "{answer}");
    assert_eq!(ours[0]["id"], "ollama");
    assert_eq!(ours[0]["name"], "Ollama");
    assert_eq!(ours[0]["models"], json!(["qwen3:8b", "gemma:2b"]));
    assert!(answer["result"]["checkedAt"].is_string(), "{answer}");
}

#[tokio::test]
async fn models_per_runtime_are_cut_at_the_bound() {
    let names: Vec<String> = (0..250).map(|n| format!("m{n}")).collect();
    let fake = ollama(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let base = format!("http://127.0.0.1:{}", fake.port);
    let answer = local(json!({"hosts": [base]})).await;
    let found = answer["result"]["runtimes"].as_array().unwrap();
    let ours = found.iter().find(|r| r["baseUrl"] == base).expect("found");
    assert_eq!(ours["models"].as_array().unwrap().len(), 200, "{answer}");
}

#[tokio::test]
async fn an_address_that_is_not_loopback_is_refused_and_never_probed() {
    let bad = [
        json!({"hosts": ["http://192.168.1.20:11434"]}),
        json!({"hosts": ["http://example.com"]}),
        json!({"hosts": ["ftp://127.0.0.1:21"]}),
        json!({"hosts": ["not a url"]}),
        json!({"hosts": 5}),
        json!({"hosts": ["http://127.0.0.1:1", "http://127.0.0.1:2", "http://127.0.0.1:3",
                         "http://127.0.0.1:4", "http://127.0.0.1:5"]}),
    ];
    for params in bad {
        let answer = local(params.clone()).await;
        assert_eq!(answer["error"]["code"], -32602, "{params}: {answer}");
    }
}

#[tokio::test]
async fn a_port_with_nothing_on_it_adds_nothing() {
    let closed = crate::local_models::fake::closed_port();
    let base = format!("http://127.0.0.1:{closed}");
    let answer = local(json!({"hosts": [base]})).await;
    let found = answer["result"]["runtimes"].as_array().unwrap();
    assert!(found.iter().all(|r| r["baseUrl"] != base), "{answer}");
}
