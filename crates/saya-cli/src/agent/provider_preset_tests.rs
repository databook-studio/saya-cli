//! A provider built from preset-resolved config talks to the configured
//! endpoint with the key header its wire protocol uses. A hosted preset's real
//! base URL cannot be reached from a test, so each case resolves the config,
//! asserts the resolved URL is the preset's, and then points only that URL at a
//! loopback server; protocol, key reference and model are the resolved ones.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use saya_agent::{ChatMessage, ChatRequest};
use saya_config::{
    ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput, ResolvedAi, resolve,
};

fn resolved_ai(config: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).expect("fixture parses"));
    resolve(input).expect("fixture resolves").ai
}

/// Sends one request through a provider built from `ai` (its base URL swapped
/// for a loopback server) and returns the request head the server received.
async fn request_head(mut ai: ResolvedAi, secrets: &[(&str, &str)]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback binds");
    ai.base_url = Some(format!("http://{}/root", listener.local_addr().unwrap()));
    ai.retry_delays_ms = Vec::new();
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
        let _ = stream.write_all(
            b"HTTP/1.1 400 Bad Request\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
        );
        String::from_utf8_lossy(&head).to_lowercase()
    });
    let resolver = MapSecretResolver::new(
        secrets
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    );
    let provider = super::build(&ai, &resolver, crate::spending::test_support::nobody())
        .expect("the provider builds");
    let _ = provider
        .complete(ChatRequest::new(
            ai.model.clone(),
            vec![ChatMessage::text("user", "hello")],
        ))
        .await;
    server.join().expect("the server thread finishes")
}

#[tokio::test]
async fn an_openai_compatible_preset_sends_its_key_as_a_bearer_token() {
    let ai = resolved_ai("[ai]\nprovider = \"groq\"\n");
    assert_eq!(
        ai.base_url.as_deref(),
        Some("https://api.groq.com/openai/v1")
    );
    let head = request_head(ai, &[("GROQ_API_KEY", "groq-sentinel")]).await;
    assert!(head.starts_with("post /root/chat/completions "), "{head}");
    assert!(
        head.contains("authorization: bearer groq-sentinel"),
        "{head}"
    );
}

#[tokio::test]
async fn the_anthropic_protocol_sends_its_key_in_the_x_api_key_header() {
    let ai = resolved_ai("[ai]\nprovider = \"anthropic\"\napi_key = { env = \"A_KEY\" }\n");
    let head = request_head(ai, &[("A_KEY", "anthropic-sentinel")]).await;
    assert!(head.starts_with("post /root/messages "), "{head}");
    assert!(head.contains("x-api-key: anthropic-sentinel"), "{head}");
}

#[tokio::test]
async fn the_gemini_protocol_sends_its_key_in_the_goog_api_key_header() {
    let ai = resolved_ai("[ai]\nprovider = \"gemini\"\napi_key = { env = \"G_KEY\" }\n");
    let head = request_head(ai, &[("G_KEY", "gemini-sentinel")]).await;
    assert!(head.starts_with("post /root/models/"), "{head}");
    assert!(head.contains("x-goog-api-key: gemini-sentinel"), "{head}");
}
