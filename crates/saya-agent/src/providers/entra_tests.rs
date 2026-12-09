//! Entra ID sign-in against a loopback token endpoint, and the whole Azure
//! request path with a token that expires, is cached and is refreshed once.

use super::{
    EntraClientCredentials, OpenAiCompatibleProvider, ProviderSettings, RequestAuth, Secret,
    UrlStyle,
    auth::{AccessToken, TokenSource},
    entra::MAX_TOKEN_RESPONSE_BYTES,
    loopback::{Loopback, Reply, header, request_line, serve},
};
use crate::{ChatMessage, ChatProvider, ChatRequest, ProviderError};
use std::{sync::Arc, time::Duration};

const SECRET: &str = "client-secret-0042";
const API_REPLY: &str =
    "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n";

fn token_body(token: &str, expires: &str) -> String {
    format!("{{\"token_type\":\"Bearer\",\"expires_in\":{expires},\"access_token\":\"{token}\"}}")
}

fn source(authority: &str) -> EntraClientCredentials {
    EntraClientCredentials::new(
        Some(authority),
        "tenant-1",
        "client-1",
        Secret::new(SECRET),
        None,
    )
    .unwrap()
}

async fn fetch(replies: Vec<Reply>) -> (Result<AccessToken, ProviderError>, Vec<String>) {
    let server = serve(replies);
    let result = source(&server.url()).fetch().await;
    (result, server.requests())
}

#[tokio::test]
async fn the_token_request_is_a_client_credentials_form_post_to_the_tenant() {
    let (result, seen) = fetch(vec![Reply::json(200, &token_body("tok-1", "3599"))]).await;
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        request_line(&seen[0]),
        "POST /tenant-1/oauth2/v2.0/token HTTP/1.1"
    );
    assert_eq!(
        header(&seen[0], "content-type").as_deref(),
        Some("application/x-www-form-urlencoded")
    );
    let body = seen[0].split("\r\n\r\n").nth(1).unwrap();
    for field in [
        "grant_type=client_credentials",
        "client_id=client-1",
        "client_secret=client-secret-0042",
        "scope=https%3A%2F%2Fcognitiveservices.azure.com%2F.default",
    ] {
        assert!(
            body.split('&').any(|part| part == field),
            "{field} in {body}"
        );
    }
}

#[tokio::test]
async fn a_stated_scope_and_an_authority_path_are_used_and_a_tenant_is_encoded() {
    let server = serve(vec![Reply::json(200, &token_body("tok-1", "3599"))]);
    let source = EntraClientCredentials::new(
        Some(&format!("{}/base/", server.url())),
        "a b",
        "client-1",
        Secret::new(SECRET),
        Some("https://example.test/.default"),
    )
    .unwrap();
    source.fetch().await.unwrap();
    let seen = server.requests();
    assert_eq!(
        request_line(&seen[0]),
        "POST /base/a%20b/oauth2/v2.0/token HTTP/1.1"
    );
    assert!(seen[0].contains("scope=https%3A%2F%2Fexample.test%2F.default"));
}

#[tokio::test]
async fn expires_in_may_be_a_string_and_a_bad_response_is_invalid() {
    let (ok, _) = fetch(vec![Reply::json(200, &token_body("tok-1", "\"3599\""))]).await;
    assert!(ok.is_ok(), "{ok:?}");
    for body in [
        token_body("tok-1", "0"),
        token_body("tok-1", "\"soon\""),
        token_body("tok-1", "-5"),
        token_body("", "3599"),
        token_body("tok\\nbad", "3599"),
        "{\"token_type\":\"Bearer\",\"expires_in\":3599}".to_owned(),
        "{\"token_type\":\"MAC\",\"expires_in\":3599,\"access_token\":\"t\"}".to_owned(),
        "not json".to_owned(),
    ] {
        let (result, _) = fetch(vec![Reply::json(200, &body)]).await;
        assert!(
            matches!(result, Err(ProviderError::InvalidResponse)),
            "{body}: {result:?}"
        );
    }
}

#[tokio::test]
async fn a_refusal_names_what_to_check_and_is_not_an_api_rejection() {
    for status in [400, 401] {
        let (result, _) = fetch(vec![Reply::json(status, "{\"error\":\"invalid_client\"}")]).await;
        let error = result.unwrap_err();
        let text = format!("{error} {error:?}");
        assert!(
            text.contains("check tenant_id, client_id and the client secret"),
            "{text}"
        );
        assert!(
            !text.contains(SECRET) && !text.contains("invalid_client"),
            "{text}"
        );
        assert!(matches!(error, ProviderError::Request(_)));
        assert!(
            !format!("{error}").starts_with("HTTP 401"),
            "must not look like an API 401"
        );
    }
}

#[tokio::test]
async fn a_throttled_or_failing_endpoint_is_transient_and_other_statuses_are_requests() {
    for status in [429, 500, 503] {
        let (result, _) = fetch(vec![Reply::json(status, "{}")]).await;
        assert!(
            matches!(result, Err(ProviderError::Unavailable(_))),
            "{status}"
        );
    }
    let (result, _) = fetch(vec![Reply::json(404, "{}")]).await;
    assert!(matches!(result, Err(ProviderError::Request(_))));
}

#[tokio::test]
async fn an_oversized_token_response_is_cut_off() {
    let padding = "a".repeat(MAX_TOKEN_RESPONSE_BYTES);
    let body = format!(
        "{{\"pad\":\"{padding}\",\"token_type\":\"Bearer\",\"expires_in\":1,\"access_token\":\"t\"}}"
    );
    let (result, _) = fetch(vec![Reply::json(200, &body)]).await;
    assert!(
        matches!(result, Err(ProviderError::Request(_))),
        "{result:?}"
    );
}

#[tokio::test]
async fn a_silent_token_endpoint_is_cut_by_the_deadline_and_a_redirect_is_not_followed() {
    let server = serve(vec![Reply::json(200, "{}").delayed(Duration::from_secs(1))]);
    let slow = EntraClientCredentials::with_timeout(
        Some(&server.url()),
        "t",
        "c",
        Secret::new(SECRET),
        None,
        Duration::from_millis(100),
    )
    .unwrap();
    let started = std::time::Instant::now();
    assert!(matches!(
        slow.fetch().await,
        Err(ProviderError::Unavailable(_))
    ));
    assert!(started.elapsed() < Duration::from_millis(900));
    let _ = server.requests();
    let (result, seen) = fetch(vec![Reply::json(307, "{}"), Reply::json(200, "{}")]).await;
    assert!(result.is_err());
    assert_eq!(
        seen.len(),
        1,
        "the secret is never replayed to a redirect target"
    );
}

#[test]
fn a_source_prints_no_secret_and_needs_a_tenant_and_a_client() {
    let source = source("http://127.0.0.1:1");
    assert!(!format!("{source:?}").contains(SECRET));
    for (tenant, client) in [("", "c"), ("t", " ")] {
        let error = EntraClientCredentials::new(None, tenant, client, Secret::new(SECRET), None)
            .unwrap_err();
        assert!(matches!(error, ProviderError::Configuration(_)));
        assert!(!format!("{error}").contains(SECRET));
    }
}

fn azure_over(api: &Loopback, auth: RequestAuth) -> OpenAiCompatibleProvider {
    let settings = ProviderSettings::new("dep", Some(api.url()))
        .with_url_style(UrlStyle::Azure { api_version: None })
        .with_retry_delays(Vec::new());
    OpenAiCompatibleProvider::with_auth(settings, Some(auth)).unwrap()
}

fn request() -> ChatRequest {
    ChatRequest::new("dep", vec![ChatMessage::text("user", "hello")])
}

#[tokio::test]
async fn a_rejected_token_is_refreshed_once_and_the_request_is_resent_with_the_new_one() {
    let tokens = serve(vec![
        Reply::json(200, &token_body("tok-1", "3599")),
        Reply::json(200, &token_body("tok-2", "3599")),
    ]);
    let api = serve(vec![
        Reply::json(401, "{}"),
        Reply::stream(API_REPLY),
        Reply::stream(API_REPLY),
    ]);
    let auth = RequestAuth::token(Arc::new(source(&tokens.url())));
    let provider = azure_over(&api, auth);
    provider.complete(request()).await.unwrap();
    provider.complete(request()).await.unwrap();
    let sent = api.requests();
    assert_eq!(sent.len(), 3);
    assert_eq!(
        header(&sent[0], "authorization").as_deref(),
        Some("Bearer tok-1")
    );
    assert_eq!(
        header(&sent[1], "authorization").as_deref(),
        Some("Bearer tok-2")
    );
    assert_eq!(
        header(&sent[2], "authorization").as_deref(),
        Some("Bearer tok-2")
    );
    assert!(
        sent.iter()
            .all(|request| header(request, "api-key").is_none())
    );
    assert_eq!(
        tokens.requests().len(),
        2,
        "the second call reused the cached token"
    );
}

#[tokio::test]
async fn a_second_rejection_is_the_answer_and_nothing_is_resent_again() {
    let tokens = serve(vec![
        Reply::json(200, &token_body("tok-1", "3599")),
        Reply::json(200, &token_body("tok-2", "3599")),
        Reply::json(200, &token_body("tok-3", "3599")),
    ]);
    let api = serve(vec![
        Reply::json(401, "{}"),
        Reply::json(401, "{}"),
        Reply::stream(API_REPLY),
    ]);
    let provider = azure_over(&api, RequestAuth::token(Arc::new(source(&tokens.url()))));
    let error = provider.complete(request()).await.unwrap_err();
    assert!(format!("{error}").contains("HTTP 401"), "{error}");
    assert_eq!(api.requests().len(), 2);
    assert_eq!(tokens.requests().len(), 2);
}

#[tokio::test]
async fn a_failing_sign_in_stops_the_request_before_anything_is_sent_to_the_api() {
    let tokens = serve(vec![Reply::json(401, "{}")]);
    let api = serve(vec![Reply::stream(API_REPLY)]);
    let provider = azure_over(&api, RequestAuth::token(Arc::new(source(&tokens.url()))));
    let error = provider.complete(request()).await.unwrap_err();
    assert!(format!("{error}").contains("check tenant_id"), "{error}");
    assert!(!format!("{error:?}").contains(SECRET));
    assert!(api.requests().is_empty());
    let _ = tokens.requests();
}
