//! Azure OpenAI over a loopback server: the URL, the query and the key header
//! the provider really sends, and that nothing else changes for a route that
//! does not ask for them.

use super::{
    OpenAiCompatibleProvider, ProviderSettings, RequestAuth, UrlStyle,
    loopback::{Reply, header, request_line, serve},
};
use crate::{ChatMessage, ChatProvider, ChatRequest, ProviderError};

const REPLY: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n";
const KEY: &str = "azure-key-0042";

fn request(model: &str) -> ChatRequest {
    ChatRequest::new(model, vec![ChatMessage::text("user", "hello")])
}

fn azure(base: &str, version: Option<&str>) -> OpenAiCompatibleProvider {
    let settings =
        ProviderSettings::new("dep.1", Some(base.to_owned())).with_url_style(UrlStyle::Azure {
            api_version: version.map(str::to_owned),
        });
    OpenAiCompatibleProvider::with_auth(settings, Some(RequestAuth::header("api-key", KEY)))
        .unwrap()
}

#[tokio::test]
async fn a_versioned_azure_request_addresses_the_deployment_with_a_query_and_an_api_key_header() {
    let server = serve(vec![Reply::stream(REPLY)]);
    let provider = azure(&server.url(), Some("2024-10-21"));
    provider.complete(request("dep.1")).await.unwrap();
    let seen = server.requests();
    assert_eq!(
        request_line(&seen[0]),
        "POST /openai/deployments/dep.1/chat/completions?api-version=2024-10-21 HTTP/1.1"
    );
    assert_eq!(header(&seen[0], "api-key").as_deref(), Some(KEY));
    assert_eq!(header(&seen[0], "authorization"), None);
}

#[tokio::test]
async fn a_versionless_azure_request_uses_the_v1_surface_without_a_query() {
    let server = serve(vec![Reply::stream(REPLY)]);
    let provider = azure(&format!("{}/", server.url()), None);
    provider.complete(request("dep.1")).await.unwrap();
    let seen = server.requests();
    assert_eq!(
        request_line(&seen[0]),
        "POST /openai/v1/chat/completions HTTP/1.1"
    );
    assert_eq!(header(&seen[0], "api-key").as_deref(), Some(KEY));
    assert_eq!(header(&seen[0], "authorization"), None);
    let body = seen[0].split("\r\n\r\n").nth(1).unwrap();
    assert!(body.contains("\"model\":\"dep.1\""), "{body}");
}

#[tokio::test]
async fn an_existing_route_still_sends_its_own_url_and_a_bearer_key() {
    let server = serve(vec![Reply::stream(REPLY)]);
    let settings = ProviderSettings::new("m", Some(format!("{}/v1", server.url())));
    let provider = OpenAiCompatibleProvider::new(settings, Some(KEY)).unwrap();
    provider.complete(request("m")).await.unwrap();
    let seen = server.requests();
    assert_eq!(request_line(&seen[0]), "POST /v1/chat/completions HTTP/1.1");
    assert_eq!(
        header(&seen[0], "authorization").as_deref(),
        Some("Bearer azure-key-0042")
    );
    assert_eq!(header(&seen[0], "api-key"), None);
}

#[test]
fn an_azure_style_without_a_base_url_is_refused_when_the_provider_is_built() {
    let settings =
        ProviderSettings::new("dep", None).with_url_style(UrlStyle::Azure { api_version: None });
    let error = OpenAiCompatibleProvider::new(settings, Some(KEY))
        .err()
        .unwrap();
    assert!(
        matches!(error, ProviderError::Configuration(_)),
        "{error:?}"
    );
    assert!(!format!("{error}").contains(KEY));
}

#[tokio::test]
async fn a_rejected_static_key_is_reported_once_and_never_resent() {
    let server = serve(vec![Reply::json(401, "{}"), Reply::stream(REPLY)]);
    let provider = azure(&server.url(), None);
    let error = provider.complete(request("dep.1")).await.unwrap_err();
    assert!(format!("{error}").contains("HTTP 401"), "{error}");
    assert!(!format!("{error:?}").contains(KEY));
    assert_eq!(server.requests().len(), 1);
}
