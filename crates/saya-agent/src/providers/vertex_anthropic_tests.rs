//! Claude on Vertex AI over loopback servers: the URL, the bearer header, the
//! body dialect (no `model`, an `anthropic_version`), and the token refresh.

use super::{
    AnthropicProvider, GoogleAuthorizedUser, ProviderSettings, RequestAuth, UrlStyle,
    VertexPublisher,
    anthropic_request::{BodyDialect, apply_dialect},
    loopback::{Loopback, Reply, header, request_line, serve},
};
use crate::{ChatMessage, ChatProvider, ChatRequest};
use serde_json::{Value, json};
use std::sync::Arc;

const REPLY: &str = concat!(
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\n",
    "event: message_stop\n",
    "data: {\"type\":\"message_stop\"}\n\n",
);
const MODEL: &str = "claude-sonnet-4@20250514";
const PATH: &str = "/v1/projects/my-proj/locations/us-east5/publishers/anthropic/models/claude-sonnet-4@20250514:streamRawPredict";

fn request() -> ChatRequest {
    ChatRequest::new(
        MODEL,
        vec![
            ChatMessage::text("system", "be brief"),
            ChatMessage::text("user", "hello"),
        ],
    )
}

fn style() -> UrlStyle {
    UrlStyle::Vertex {
        project: "my-proj".into(),
        location: "us-east5".into(),
        publisher: VertexPublisher::Anthropic,
    }
}

fn vertex(api: &Loopback, auth: RequestAuth) -> AnthropicProvider {
    let settings = ProviderSettings::new(MODEL, Some(api.url()))
        .with_url_style(style())
        .with_retry_delays(Vec::new());
    AnthropicProvider::with_auth(settings, Some(auth)).unwrap()
}

fn body(request: &str) -> Value {
    serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap()
}

#[tokio::test]
async fn a_claude_request_names_the_model_in_the_url_and_the_version_in_the_body() {
    let api = serve(vec![Reply::stream(REPLY)]);
    let reply = vertex(&api, RequestAuth::bearer("ya29.ready"))
        .complete(request())
        .await
        .unwrap();
    assert_eq!(reply.message.content, "ok");
    let seen = api.requests();
    assert_eq!(request_line(&seen[0]), format!("POST {PATH} HTTP/1.1"));
    assert_eq!(
        header(&seen[0], "authorization").as_deref(),
        Some("Bearer ya29.ready")
    );
    assert_eq!(header(&seen[0], "x-api-key"), None);
    assert_eq!(
        header(&seen[0], "anthropic-version"),
        None,
        "the version rides in the body on Vertex"
    );
    let sent = body(&seen[0]);
    assert_eq!(sent["anthropic_version"], "vertex-2023-10-16");
    assert!(sent.get("model").is_none(), "{sent}");
    assert_eq!(sent["stream"], true);
    assert_eq!(sent["messages"][0]["content"], "hello");
}

#[tokio::test]
async fn the_native_route_still_sends_its_model_its_header_and_no_body_version() {
    let api = serve(vec![Reply::stream(REPLY)]);
    let settings = ProviderSettings::new("claude-x", Some(format!("{}/v1", api.url())))
        .with_retry_delays(Vec::new());
    AnthropicProvider::new(settings, Some("key-1"))
        .unwrap()
        .complete(ChatRequest::new(
            "claude-x",
            vec![ChatMessage::text("user", "hi")],
        ))
        .await
        .unwrap();
    let seen = api.requests();
    assert_eq!(request_line(&seen[0]), "POST /v1/messages HTTP/1.1");
    assert_eq!(header(&seen[0], "x-api-key").as_deref(), Some("key-1"));
    assert_eq!(
        header(&seen[0], "anthropic-version").as_deref(),
        Some("2023-06-01")
    );
    let sent = body(&seen[0]);
    assert_eq!(sent["model"], "claude-x");
    assert!(sent.get("anthropic_version").is_none());
}

#[test]
fn the_dialect_only_rewrites_a_vertex_body() {
    let original = json!({"model": "m", "stream": true, "max_tokens": 5});
    let mut standard = original.clone();
    apply_dialect(&mut standard, BodyDialect::Standard);
    assert_eq!(standard, original);
    let mut vertex = original;
    apply_dialect(&mut vertex, BodyDialect::Vertex);
    assert_eq!(
        vertex,
        json!({"anthropic_version": "vertex-2023-10-16", "stream": true, "max_tokens": 5})
    );
}

fn adc_source(token_host: &str) -> GoogleAuthorizedUser {
    let file = "{\"type\":\"authorized_user\",\"client_id\":\"c\",\"client_secret\":\"s\",\
                \"refresh_token\":\"r\"}";
    GoogleAuthorizedUser::from_json(file.as_bytes(), Some(token_host)).unwrap()
}

fn token(value: &str) -> String {
    format!("{{\"token_type\":\"Bearer\",\"expires_in\":3599,\"access_token\":\"{value}\"}}")
}

#[tokio::test]
async fn a_rejected_token_is_refreshed_once_and_a_second_rejection_is_the_answer() {
    let tokens = serve(vec![
        Reply::json(200, &token("tok-1")),
        Reply::json(200, &token("tok-2")),
    ]);
    let api = serve(vec![Reply::json(401, "{}"), Reply::stream(REPLY)]);
    let provider = vertex(
        &api,
        RequestAuth::token(Arc::new(adc_source(&tokens.url()))),
    );
    provider.complete(request()).await.unwrap();
    let sent = api.requests();
    assert_eq!(
        header(&sent[0], "authorization").as_deref(),
        Some("Bearer tok-1")
    );
    assert_eq!(
        header(&sent[1], "authorization").as_deref(),
        Some("Bearer tok-2")
    );
    assert_eq!(tokens.requests().len(), 2);

    let tokens = serve(vec![
        Reply::json(200, &token("tok-1")),
        Reply::json(200, &token("tok-2")),
    ]);
    let api = serve(vec![Reply::json(401, "{}"), Reply::json(401, "{}")]);
    let provider = vertex(
        &api,
        RequestAuth::token(Arc::new(adc_source(&tokens.url()))),
    );
    let error = provider.complete(request()).await.unwrap_err();
    assert!(format!("{error}").contains("HTTP 401"), "{error}");
    assert_eq!(api.requests().len(), 2);
    let _ = tokens.requests();
}

#[test]
fn a_vertex_route_without_project_or_location_does_not_build() {
    let settings = ProviderSettings::new("m", None).with_url_style(UrlStyle::Vertex {
        project: "p".into(),
        location: String::new(),
        publisher: VertexPublisher::Anthropic,
    });
    assert!(AnthropicProvider::with_auth(settings, Some(RequestAuth::bearer("t"))).is_err());
}

#[tokio::test]
async fn a_claude_request_carries_the_quota_project_when_stated() {
    let api = serve(vec![Reply::stream(REPLY)]);
    let settings = ProviderSettings::new(MODEL, Some(api.url()))
        .with_url_style(style())
        .with_quota_project(Some("billing-proj".into()))
        .with_retry_delays(Vec::new());
    AnthropicProvider::with_auth(settings, Some(RequestAuth::bearer("t")))
        .unwrap()
        .complete(request())
        .await
        .unwrap();
    let seen = api.requests();
    assert_eq!(
        header(&seen[0], "x-goog-user-project").as_deref(),
        Some("billing-proj")
    );
}
