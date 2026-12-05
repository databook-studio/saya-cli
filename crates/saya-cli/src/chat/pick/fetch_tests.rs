//! The model listing against a fake loopback endpoint: the two wire shapes,
//! and every way the answer can be refused.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use saya_config::AiProvider;

use super::{FetchSpec, Listing, MAX_ENTRIES, fetch_models};

/// Serves `reply` to one request on a loopback port and returns what the
/// request head said. `stall` holds the connection open without answering.
fn serve(reply: Vec<u8>, stall: bool) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback binds");
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("one request arrives");
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte).unwrap_or(0) == 0 {
                break;
            }
            head.push(byte[0]);
        }
        if stall {
            thread::sleep(Duration::from_millis(800));
        } else {
            let _ = stream.write_all(&reply);
        }
        String::from_utf8_lossy(&head).to_lowercase()
    });
    (base, server)
}

fn json(status: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn spec(protocol: AiProvider, base: String) -> FetchSpec {
    FetchSpec {
        protocol,
        base_url: Some(base),
        key: Some("sk-test".into()),
        timeout: Duration::from_secs(5),
    }
}

fn failure(listing: Listing) -> String {
    match listing {
        Listing::Failed(reason) => reason,
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[tokio::test]
async fn an_openai_compatible_listing_is_read_from_models_with_the_key() {
    let (base, server) = serve(json("200 OK", r#"{"data":[{"id":"a"},{"id":"b"}]}"#), false);
    let listing = fetch_models(&spec(AiProvider::OpenaiCompatible, base)).await;
    assert_eq!(listing, Listing::Listed(vec!["a".into(), "b".into()]));
    let head = server.join().unwrap();
    assert!(head.starts_with("get /v1/models "), "{head}");
    assert!(head.contains("authorization: bearer sk-test"), "{head}");
}

#[tokio::test]
async fn an_ollama_listing_is_read_from_api_tags() {
    let body = r#"{"models":[{"name":"llama3.1:8b"},{"name":"qwen3"}]}"#;
    let (base, server) = serve(json("200 OK", body), false);
    let base = base.trim_end_matches("/v1").to_owned();
    let listing = fetch_models(&spec(AiProvider::Ollama, base)).await;
    assert_eq!(
        listing,
        Listing::Listed(vec!["llama3.1:8b".into(), "qwen3".into()])
    );
    assert!(server.join().unwrap().starts_with("get /api/tags "));
}

#[tokio::test]
async fn more_entries_than_the_cap_are_cut_at_the_cap() {
    let entries: Vec<String> = (0..MAX_ENTRIES * 3)
        .map(|n| format!(r#"{{"id":"m{n}"}}"#))
        .collect();
    let body = format!(r#"{{"data":[{}]}}"#, entries.join(","));
    let (base, _server) = serve(json("200 OK", &body), false);
    let Listing::Listed(ids) = fetch_models(&spec(AiProvider::Openai, base)).await else {
        panic!("a long listing is still a listing");
    };
    assert_eq!(ids.len(), MAX_ENTRIES);
    assert_eq!(ids[0], "m0");
}

#[tokio::test]
async fn an_oversize_body_is_refused() {
    let entries: Vec<String> = (0..30_000)
        .map(|n| format!(r#"{{"id":"m{n}-{}"}}"#, "x".repeat(100)))
        .collect();
    let body = format!(r#"{{"data":[{}]}}"#, entries.join(","));
    assert!(body.len() > 2_200_000);
    let (base, _server) = serve(json("200 OK", &body), false);
    let reason = failure(fetch_models(&spec(AiProvider::Openai, base)).await);
    assert!(reason.contains("too large"), "{reason}");
}

#[tokio::test]
async fn a_slow_endpoint_times_out() {
    let (base, _server) = serve(Vec::new(), true);
    let mut slow = spec(AiProvider::Openai, base);
    slow.timeout = Duration::from_millis(150);
    let reason = failure(fetch_models(&slow).await);
    assert!(reason.contains("timed out"), "{reason}");
}

#[tokio::test]
async fn an_http_error_is_a_failure_that_names_the_status_and_never_the_key() {
    let (base, _server) = serve(
        json("401 Unauthorized", r#"{"error":"sk-test bad"}"#),
        false,
    );
    let reason = failure(fetch_models(&spec(AiProvider::Openai, base)).await);
    assert_eq!(reason, "HTTP 401");
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let reply = b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
    let (base, _server) = serve(reply, false);
    let reason = failure(fetch_models(&spec(AiProvider::Openai, base)).await);
    assert_eq!(reason, "HTTP 302");
}

#[tokio::test]
async fn a_body_of_the_wrong_shape_is_a_failure() {
    let (base, _server) = serve(json("200 OK", r#"{"nope":1}"#), false);
    let reason = failure(fetch_models(&spec(AiProvider::Openai, base)).await);
    assert!(reason.contains("unexpected"), "{reason}");
}

#[tokio::test]
async fn protocols_without_a_listing_send_nothing() {
    for protocol in [AiProvider::Anthropic, AiProvider::Gemini] {
        let listing = fetch_models(&FetchSpec {
            protocol,
            base_url: Some("http://127.0.0.1:9/v1".into()),
            key: None,
            timeout: Duration::from_millis(100),
        })
        .await;
        assert_eq!(listing, Listing::Unsupported);
    }
}
