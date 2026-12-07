//! Discovery against fake loopback runtimes on ephemeral ports.

use std::time::{Duration, Instant};

use super::fake::{Fake, Reply, closed_port};
use super::{Limits, Runtime, Target, ToolSupport, discover_with};
use crate::chat::pick::{MAX_BODY_BYTES, MAX_ENTRIES};

fn limits() -> Limits {
    Limits {
        connect: Duration::from_millis(200),
        total: Duration::from_millis(400),
        parallel: 4,
    }
}

fn target(runtime: Runtime, port: u16) -> Target {
    Target::new(runtime, "127.0.0.1", port).unwrap()
}

fn json(text: &str) -> Reply {
    Reply::Json(text.to_owned())
}

fn ollama() -> Fake {
    Fake::start(&[
        (
            "GET /api/tags",
            json(r#"{"models":[{"name":"qwen3:8b"},{"name":"gemma:2b"},{"name":"mystery"}]}"#),
        ),
        (
            "POST /api/show",
            json(r#"{"capabilities":["completion","tools"]}"#),
        ),
    ])
}

fn ids(found: &super::Found) -> Vec<&str> {
    found.models.iter().map(|m| m.id.as_str()).collect()
}

#[tokio::test]
async fn an_ollama_runtime_is_found_with_its_models() {
    let fake = ollama();
    let found = discover_with(&[target(Runtime::Ollama, fake.port)], limits()).await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].runtime, Runtime::Ollama);
    assert_eq!(found[0].base_url, format!("http://127.0.0.1:{}", fake.port));
    assert_eq!(ids(&found[0]), ["qwen3:8b", "gemma:2b", "mystery"]);
}

#[tokio::test]
async fn the_other_three_shapes_are_each_recognised_on_their_own_endpoint() {
    let lm = Fake::start(&[(
        "GET /api/v0/models",
        json(r#"{"data":[{"id":"qwen-chat","type":"llm"},{"id":"embed","type":"embeddings"}]}"#),
    )]);
    let llama = Fake::start(&[
        (
            "GET /props",
            json(r#"{"default_generation_settings":{},"total_slots":1}"#),
        ),
        ("GET /v1/models", json(r#"{"data":[{"id":"gguf-model"}]}"#)),
    ]);
    let vllm = Fake::start(&[(
        "GET /v1/models",
        json(r#"{"data":[{"id":"org/model","owned_by":"vllm"}]}"#),
    )]);
    let found = discover_with(
        &[
            target(Runtime::LmStudio, lm.port),
            target(Runtime::LlamaCpp, llama.port),
            target(Runtime::Vllm, vllm.port),
        ],
        limits(),
    )
    .await;
    assert_eq!(found.len(), 3);
    assert_eq!(found[0].runtime, Runtime::LmStudio);
    assert_eq!(
        found[0].base_url,
        format!("http://127.0.0.1:{}/v1", lm.port)
    );
    assert_eq!(ids(&found[0]), ["qwen-chat"]);
    assert_eq!(found[1].runtime, Runtime::LlamaCpp);
    assert_eq!(
        found[1].base_url,
        format!("http://127.0.0.1:{}/v1", llama.port)
    );
    assert_eq!(ids(&found[1]), ["gguf-model"]);
    assert_eq!(found[2].runtime, Runtime::Vllm);
    assert_eq!(ids(&found[2]), ["org/model"]);
    assert!(
        found
            .iter()
            .all(|f| f.models.iter().all(|m| m.tools == ToolSupport::Unknown))
    );
}

#[tokio::test]
async fn a_port_with_nothing_listening_finds_nothing() {
    let found = discover_with(&[target(Runtime::Ollama, closed_port())], limits()).await;
    assert!(found.is_empty());
}

#[tokio::test]
async fn a_random_service_on_the_port_is_not_mistaken_for_a_runtime() {
    // It answers every probe path with something plausible.
    let generic = json(r#"{"data":[{"id":"gpt-pretend","owned_by":"someone"}]}"#);
    let impostor = Fake::start(&[
        ("GET /v1/models", generic.clone()),
        ("GET /api/v0/models", generic),
        ("GET /props", json(r#"{"hello":"world"}"#)),
        ("GET /api/tags", json(r#"{"unrelated":true}"#)),
    ]);
    let found = discover_with(
        &[
            target(Runtime::Ollama, impostor.port),
            target(Runtime::LmStudio, impostor.port),
            target(Runtime::LlamaCpp, impostor.port),
            target(Runtime::Vllm, impostor.port),
        ],
        limits(),
    )
    .await;
    assert!(found.is_empty(), "{found:?}");
}

#[tokio::test]
async fn an_oversize_answer_is_refused_not_truncated() {
    let fake = Fake::start(&[("GET /api/tags", Reply::Huge(MAX_BODY_BYTES + 1))]);
    let limits = Limits {
        total: Duration::from_secs(5),
        ..limits()
    };
    let found = discover_with(&[target(Runtime::Ollama, fake.port)], limits).await;
    assert!(found.is_empty());
}

#[tokio::test]
async fn a_slow_runtime_is_given_up_on_at_the_timeout() {
    let fake = Fake::start(&[("GET /api/tags", Reply::Stall)]);
    let started = Instant::now();
    let found = discover_with(&[target(Runtime::Ollama, fake.port)], limits()).await;
    assert!(found.is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn more_models_than_the_cap_are_cut_and_said_so() {
    let names: Vec<String> = (0..MAX_ENTRIES + 25)
        .map(|n| format!(r#"{{"id":"m{n}","owned_by":"vllm"}}"#))
        .collect();
    let body = format!(r#"{{"data":[{}]}}"#, names.join(","));
    let fake = Fake::start(&[("GET /v1/models", json(&body))]);
    let found = discover_with(&[target(Runtime::Vllm, fake.port)], limits()).await;
    assert_eq!(found[0].models.len(), MAX_ENTRIES);
    assert!(found[0].truncated);
}

#[tokio::test]
async fn ollama_capabilities_say_yes_no_or_nothing() {
    let cases = [
        (Some(r#"{"capabilities":["completion"]}"#), ToolSupport::No),
        (
            Some(r#"{"capabilities":["completion","tools"]}"#),
            ToolSupport::Yes,
        ),
        (Some(r#"{"details":{}}"#), ToolSupport::Unknown),
        (None, ToolSupport::Unknown),
    ];
    for (show, expected) in cases {
        let mut routes = vec![("GET /api/tags", json(r#"{"models":[{"name":"a"}]}"#))];
        if let Some(show) = show {
            routes.push(("POST /api/show", json(show)));
        }
        let fake = Fake::start(&routes);
        let found = discover_with(&[target(Runtime::Ollama, fake.port)], limits()).await;
        assert_eq!(found[0].models[0].tools, expected, "{show:?}");
    }
}

#[tokio::test]
async fn each_model_costs_one_capability_lookup_and_nothing_else() {
    let fake = ollama();
    let _ = discover_with(&[target(Runtime::Ollama, fake.port)], limits()).await;
    // One tag list, then one lookup for each of the three models.
    assert_eq!(fake.hits(), 4);
}

/// The child half of the proxy test: it runs only when the parent set the
/// marker, with a proxy variable pointing at an unused loopback port.
#[tokio::test]
async fn proxy_child_discovery_reaches_the_runtime() {
    if std::env::var_os("SAYA_PROXY_TEST_CHILD").is_none() {
        return;
    }
    let fake = ollama();
    let found = discover_with(&[target(Runtime::Ollama, fake.port)], limits()).await;
    assert_eq!(found.len(), 1, "the probe must not go through the proxy");
}

/// A proxy variable must never carry a loopback probe off the machine. The
/// environment is set on a child process, never on this one.
#[test]
fn a_proxy_variable_does_not_divert_a_discovery_probe() {
    let dead = closed_port();
    let proxy = format!("http://127.0.0.1:{dead}");
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "local_models::discover_tests::proxy_child_discovery_reaches_the_runtime",
            "--nocapture",
        ])
        .env("SAYA_PROXY_TEST_CHILD", "1")
        .env("ALL_PROXY", &proxy)
        .env("HTTP_PROXY", &proxy)
        .env("http_proxy", &proxy)
        .env("all_proxy", &proxy)
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .output()
        .expect("the test binary re-runs");
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
