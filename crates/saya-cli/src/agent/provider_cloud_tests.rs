//! Cloud presets build through the same `build` as every provider. A hosted
//! resource cannot be reached from a test, so each case points the stated
//! resource root at a loopback server and reads what really went out.

use saya_agent::{ChatMessage, ChatRequest};
use saya_config::{
    ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput, ResolvedAi, resolve,
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
};

fn resolved_ai(config: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).expect("fixture parses"));
    resolve(input).expect("fixture resolves").ai
}

fn resolver(secrets: &[(&str, &str)]) -> MapSecretResolver {
    MapSecretResolver::new(
        secrets
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    )
}

fn error_of(ai: &ResolvedAi, secrets: &[(&str, &str)]) -> String {
    match super::build(ai, &resolver(secrets)) {
        Ok(_) => panic!("the provider must not build"),
        Err(error) => error.to_string(),
    }
}

/// Serves one reply per connection and returns every request head and body,
/// lowercased, in order.
fn serve(replies: Vec<(u16, &'static str)>) -> (String, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback binds");
    let root = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let mut seen = Vec::new();
        for (status, body) in replies {
            let (mut stream, _) = listener.accept().expect("a request arrives");
            let mut bytes = Vec::new();
            let mut buffer = [0_u8; 4096];
            let head_end = loop {
                let count = stream.read(&mut buffer).unwrap_or(0);
                bytes.extend_from_slice(&buffer[..count]);
                if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                    break end + 4;
                }
                if count == 0 {
                    break bytes.len();
                }
            };
            let head = String::from_utf8_lossy(&bytes[..head_end]).to_lowercase();
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            while bytes.len() < head_end + length {
                let count = stream.read(&mut buffer).unwrap_or(0);
                if count == 0 {
                    break;
                }
                bytes.extend_from_slice(&buffer[..count]);
            }
            seen.push(String::from_utf8_lossy(&bytes).to_lowercase());
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
        seen
    });
    (root, handle)
}

async fn send(ai: &ResolvedAi, secrets: &[(&str, &str)]) {
    let provider = super::build(ai, &resolver(secrets)).expect("the provider builds");
    let _ = provider
        .complete(ChatRequest::new(
            ai.model.clone(),
            vec![ChatMessage::text("user", "hello")],
        ))
        .await;
}

#[tokio::test]
async fn an_azure_key_route_addresses_the_deployment_and_sends_the_api_key_header() {
    let (root, server) = serve(vec![(400, "{}")]);
    let mut ai = resolved_ai(&format!(
        "[ai]\nprovider = 'azure'\nmodel = 'dep.1'\nbase_url = '{root}'\nretry_delays_ms = []\n\
         [ai.cloud]\napi_version = '2024-10-21'\n"
    ));
    ai.retry_delays_ms = Vec::new();
    send(&ai, &[("AZURE_OPENAI_API_KEY", "azure-sentinel")]).await;
    let seen = server.join().unwrap();
    assert!(
        seen[0]
            .starts_with("post /openai/deployments/dep.1/chat/completions?api-version=2024-10-21 "),
        "{}",
        seen[0]
    );
    assert!(seen[0].contains("api-key: azure-sentinel"), "{}", seen[0]);
    assert!(!seen[0].contains("authorization:"), "{}", seen[0]);
}

#[tokio::test]
async fn an_azure_route_without_a_version_uses_the_versionless_surface() {
    let (root, server) = serve(vec![(400, "{}")]);
    let mut ai = resolved_ai(&format!(
        "[ai]\nprovider = 'azure'\nmodel = 'dep'\nbase_url = '{root}'\n"
    ));
    ai.retry_delays_ms = Vec::new();
    send(&ai, &[("AZURE_OPENAI_API_KEY", "azure-sentinel")]).await;
    let seen = server.join().unwrap();
    assert!(
        seen[0].starts_with("post /openai/v1/chat/completions "),
        "{}",
        seen[0]
    );
}

#[test]
fn an_azure_route_without_a_resource_root_names_the_missing_setting() {
    let ai = resolved_ai("[ai]\nprovider = 'azure'\n");
    let error = error_of(&ai, &[("AZURE_OPENAI_API_KEY", "azure-sentinel")]);
    assert!(error.contains("ai.base_url"), "{error}");
    assert!(!error.contains("azure-sentinel"), "{error}");
}

#[test]
fn an_azure_route_without_its_key_is_a_value_free_error() {
    let ai = resolved_ai("[ai]\nprovider = 'azure'\nbase_url = 'https://r.openai.azure.com'\n");
    let error = error_of(&ai, &[]);
    assert!(error.contains("API key unavailable"), "{error}");
}

#[test]
fn an_auth_mode_that_is_not_an_azure_one_is_refused_by_name() {
    let ai = resolved_ai(
        "[ai]\nprovider = 'azure'\nbase_url = 'https://r.openai.azure.com'\n\
         [ai.cloud]\nauth = 'aws'\n",
    );
    let error = error_of(&ai, &[("AZURE_OPENAI_API_KEY", "azure-sentinel")]);
    assert!(error.contains("not an Azure OpenAI setting"), "{error}");
}

#[test]
fn a_plain_provider_ignores_a_stated_cloud_table() {
    let ai = resolved_ai("[ai]\nprovider = 'groq'\n[ai.cloud]\nauth = 'aws'\n");
    assert!(super::build(&ai, &resolver(&[("GROQ_API_KEY", "k")])).is_ok());
}
