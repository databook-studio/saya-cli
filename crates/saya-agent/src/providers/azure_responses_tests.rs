//! Azure OpenAI with `api = "responses"` over a loopback server: the URL, the
//! credential header and the body bytes the existing Responses provider sends
//! on the Azure route. The body is compared with a recorded-shape fixture.

use super::{
    OpenAiResponsesProvider, ProviderSettings, RequestAuth, UrlStyle,
    loopback::{Reply, header, request_line, serve},
};
use crate::{ChatMessage, ChatProvider, ChatRequest, ProviderError};

const REPLY: &str = include_str!("../../tests/fixtures/responses/text_only.sse");
const BODY: &str = include_str!("../../tests/fixtures/azure/responses_request_body.json");
const KEY: &str = "azure-key-0042";

fn request() -> ChatRequest {
    ChatRequest::new("dep.1", vec![ChatMessage::text("user", "hello")])
}

fn azure(base: &str, version: Option<&str>, auth: RequestAuth) -> OpenAiResponsesProvider {
    let settings =
        ProviderSettings::new("dep.1", Some(base.to_owned())).with_url_style(UrlStyle::Azure {
            api_version: version.map(str::to_owned),
        });
    OpenAiResponsesProvider::with_auth(settings, Some(auth)).unwrap()
}

fn body_of(raw: &str) -> &str {
    raw.split("\r\n\r\n").nth(1).unwrap()
}

#[tokio::test]
async fn the_v1_surface_posts_the_fixture_body_with_an_api_key_header() {
    let server = serve(vec![Reply::stream(REPLY)]);
    let provider = azure(&server.url(), None, RequestAuth::header("api-key", KEY));
    let reply = provider.complete(request()).await.unwrap();
    assert_eq!(reply.message.content, "Hello");
    let seen = server.requests();
    assert_eq!(request_line(&seen[0]), "POST /openai/v1/responses HTTP/1.1");
    assert_eq!(header(&seen[0], "api-key").as_deref(), Some(KEY));
    assert_eq!(header(&seen[0], "authorization"), None);
    assert_eq!(body_of(&seen[0]), BODY.trim_end());
}

#[tokio::test]
async fn an_api_version_addresses_the_deployment_with_a_query() {
    let server = serve(vec![Reply::stream(REPLY)]);
    let provider = azure(
        &format!("{}/", server.url()),
        Some("2025-04-01-preview"),
        RequestAuth::header("api-key", KEY),
    );
    provider.complete(request()).await.unwrap();
    let seen = server.requests();
    assert_eq!(
        request_line(&seen[0]),
        "POST /openai/deployments/dep.1/responses?api-version=2025-04-01-preview HTTP/1.1"
    );
    assert_eq!(body_of(&seen[0]), BODY.trim_end());
}

#[tokio::test]
async fn an_entra_token_is_sent_as_a_bearer_and_no_api_key_header() {
    let server = serve(vec![Reply::stream(REPLY)]);
    let provider = azure(&server.url(), None, RequestAuth::bearer("entra-token-7"));
    provider.complete(request()).await.unwrap();
    let seen = server.requests();
    assert_eq!(
        header(&seen[0], "authorization").as_deref(),
        Some("Bearer entra-token-7")
    );
    assert_eq!(header(&seen[0], "api-key"), None);
}

#[tokio::test]
async fn a_rejected_static_key_is_reported_once_and_never_resent_or_echoed() {
    let server = serve(vec![Reply::json(401, "{}"), Reply::stream(REPLY)]);
    let provider = azure(&server.url(), None, RequestAuth::header("api-key", KEY));
    let error = provider.complete(request()).await.unwrap_err();
    assert!(format!("{error}").contains("HTTP 401"), "{error}");
    assert!(!format!("{error:?}").contains(KEY));
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn an_azure_responses_route_without_a_base_url_is_refused_when_built() {
    let settings =
        ProviderSettings::new("dep", None).with_url_style(UrlStyle::Azure { api_version: None });
    let error = OpenAiResponsesProvider::with_auth(settings, Some(RequestAuth::bearer(KEY)))
        .err()
        .unwrap();
    assert!(
        matches!(error, ProviderError::Configuration(_)),
        "{error:?}"
    );
}
