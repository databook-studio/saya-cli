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

pub(super) fn resolved_ai(config: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).expect("fixture parses"));
    resolve(input).expect("fixture resolves").ai
}

pub(super) fn resolver(secrets: &[(&str, &str)]) -> MapSecretResolver {
    MapSecretResolver::new(
        secrets
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    )
}

fn error_of(ai: &ResolvedAi, secrets: &[(&str, &str)]) -> String {
    match super::build(
        ai,
        &resolver(secrets),
        crate::spending::test_support::nobody(),
    ) {
        Ok(_) => panic!("the provider must not build"),
        Err(error) => error.to_string(),
    }
}

/// Serves one reply per connection and returns every request head and body,
/// lowercased, in order.
pub(super) fn serve(
    replies: Vec<(u16, &'static str)>,
) -> (String, thread::JoinHandle<Vec<String>>) {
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
    let provider = super::build(
        ai,
        &resolver(secrets),
        crate::spending::test_support::nobody(),
    )
    .expect("the provider builds");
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
    assert!(
        super::build(
            &ai,
            &resolver(&[("GROQ_API_KEY", "k")]),
            crate::spending::test_support::nobody()
        )
        .is_ok()
    );
}

const API_REPLY: &str =
    "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n";
const TOKEN: &str =
    "{\"token_type\":\"Bearer\",\"expires_in\":3599,\"access_token\":\"entra-token-1\"}";

fn entra_config(api_root: &str, cloud: &str) -> ResolvedAi {
    resolved_ai(&format!(
        "[ai]\nprovider = 'azure'\nmodel = 'dep'\nbase_url = '{api_root}'\n\
         [ai.cloud]\nauth = 'entra'\n{cloud}"
    ))
}

#[tokio::test]
async fn a_ready_entra_token_is_sent_as_a_bearer_and_no_api_key_is_needed() {
    let (root, server) = serve(vec![(400, "{}")]);
    let ai = entra_config(&root, "credentials = { env = 'SAYA_AZ_TOKEN' }\n");
    send(&ai, &[("SAYA_AZ_TOKEN", "ready-token-sentinel")]).await;
    let seen = server.join().unwrap();
    assert!(
        seen[0].starts_with("post /openai/v1/chat/completions "),
        "{}",
        seen[0]
    );
    assert!(
        seen[0].contains("authorization: bearer ready-token-sentinel"),
        "{}",
        seen[0]
    );
    assert!(!seen[0].contains("api-key:"), "{}", seen[0]);
}

#[tokio::test]
async fn client_credentials_sign_in_through_the_stated_authority_then_call_the_api() {
    let (authority, tokens) = serve(vec![(200, TOKEN)]);
    let (root, api) = serve(vec![(200, API_REPLY)]);
    let ai = entra_config(
        &root,
        &format!(
            "tenant_id = 'tenant-1'\nclient_id = 'client-1'\n\
             client_secret = {{ env = 'SAYA_AZ_SECRET' }}\nauthority_host = '{authority}'\n"
        ),
    );
    send(&ai, &[("SAYA_AZ_SECRET", "secret-sentinel")]).await;
    let token_request = tokens.join().unwrap().remove(0);
    assert!(
        token_request.starts_with("post /tenant-1/oauth2/v2.0/token "),
        "{token_request}"
    );
    assert!(
        token_request.contains("client_secret=secret-sentinel"),
        "{token_request}"
    );
    let api_request = api.join().unwrap().remove(0);
    assert!(
        api_request.contains("authorization: bearer entra-token-1"),
        "{api_request}"
    );
    assert!(!api_request.contains("secret-sentinel"), "{api_request}");
}

#[test]
fn a_ready_token_wins_over_client_credentials() {
    let ai = entra_config(
        "https://r.openai.azure.com",
        "credentials = { env = 'SAYA_AZ_TOKEN' }\ntenant_id = 't'\nclient_id = 'c'\n\
         client_secret = { env = 'SAYA_AZ_SECRET' }\n",
    );
    // Only the token resolves: client credentials would need the secret.
    assert!(
        super::build(
            &ai,
            &resolver(&[("SAYA_AZ_TOKEN", "t")]),
            crate::spending::test_support::nobody()
        )
        .is_ok()
    );
}

#[test]
fn an_unresolvable_entra_credential_is_a_value_free_error() {
    let ai = entra_config(
        "https://r.openai.azure.com",
        "credentials = { env = 'SAYA_AZ_TOKEN' }\n",
    );
    let error = error_of(&ai, &[]);
    assert!(error.contains("Entra credential unavailable"), "{error}");
    let ai = entra_config(
        "https://r.openai.azure.com",
        "tenant_id = 't'\nclient_id = 'c'\nclient_secret = { env = 'SAYA_AZ_SECRET' }\n",
    );
    let error = error_of(&ai, &[]);
    assert!(error.contains("Entra credential unavailable"), "{error}");
}

#[test]
fn an_entra_route_missing_its_credentials_names_the_settings() {
    let ai = entra_config("https://r.openai.azure.com", "");
    let error = error_of(&ai, &[]);
    assert!(error.contains("ai.cloud.credentials"), "{error}");
    let ai = entra_config(
        "https://r.openai.azure.com",
        "tenant_id = 't'\nclient_id = 'c'\n",
    );
    let error = error_of(&ai, &[]);
    assert!(error.contains("client_secret"), "{error}");
}

const RESPONSES_REPLY: &str = "event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"id\":\"r\",\"status\":\"completed\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}}\n\n";

#[tokio::test]
async fn an_azure_responses_route_posts_to_the_v1_responses_path_with_the_api_key_header() {
    let (root, server) = serve(vec![(200, RESPONSES_REPLY)]);
    let ai = resolved_ai(&format!(
        "[ai]\nprovider = 'azure'\nmodel = 'dep.1'\nbase_url = '{root}'\napi = 'responses'\n"
    ));
    send(&ai, &[("AZURE_OPENAI_API_KEY", "azure-sentinel")]).await;
    let seen = server.join().unwrap();
    assert!(
        seen[0].starts_with("post /openai/v1/responses "),
        "{}",
        seen[0]
    );
    assert!(seen[0].contains("api-key: azure-sentinel"), "{}", seen[0]);
    assert!(!seen[0].contains("authorization:"), "{}", seen[0]);
    assert!(seen[0].contains("\"store\":false"), "{}", seen[0]);
    assert!(seen[0].contains("\"model\":\"dep.1\""), "{}", seen[0]);
}

#[tokio::test]
async fn an_azure_responses_route_with_an_api_version_addresses_the_deployment() {
    let (root, server) = serve(vec![(200, RESPONSES_REPLY)]);
    let ai = resolved_ai(&format!(
        "[ai]\nprovider = 'azure'\nmodel = 'dep.1'\nbase_url = '{root}'\napi = 'responses'\n\
         [ai.cloud]\napi_version = '2025-04-01-preview'\n"
    ));
    send(&ai, &[("AZURE_OPENAI_API_KEY", "azure-sentinel")]).await;
    let seen = server.join().unwrap();
    assert!(
        seen[0].starts_with(
            "post /openai/deployments/dep.1/responses?api-version=2025-04-01-preview "
        ),
        "{}",
        seen[0]
    );
}

#[tokio::test]
async fn an_azure_responses_route_sends_a_ready_entra_token_as_a_bearer() {
    let (root, server) = serve(vec![(200, RESPONSES_REPLY)]);
    let ai = resolved_ai(&format!(
        "[ai]\nprovider = 'azure'\nmodel = 'dep'\nbase_url = '{root}'\napi = 'responses'\n\
         [ai.cloud]\nauth = 'entra'\ncredentials = {{ env = 'AZ_TOKEN' }}\n"
    ));
    send(&ai, &[("AZ_TOKEN", "entra-sentinel")]).await;
    let seen = server.join().unwrap();
    assert!(
        seen[0].starts_with("post /openai/v1/responses "),
        "{}",
        seen[0]
    );
    assert!(
        seen[0].contains("authorization: bearer entra-sentinel"),
        "{}",
        seen[0]
    );
    assert!(!seen[0].contains("api-key:"), "{}", seen[0]);
}
