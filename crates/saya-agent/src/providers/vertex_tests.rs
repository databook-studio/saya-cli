//! Gemini on Vertex AI over loopback servers: the URL, the bearer header and
//! the body the provider really sends, and the token refresh on a 401.

use super::{
    GeminiProvider, GoogleAuthorizedUser, ProviderSettings, RequestAuth, UrlStyle, VertexPublisher,
    loopback::{Loopback, Reply, header, request_line, serve},
};
use crate::{ChatMessage, ChatProvider, ChatRequest};
use std::sync::Arc;

const REPLY: &str = "{\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"ok\"}]}}]}";
const PATH: &str = "/v1/projects/my-proj/locations/us-central1/publishers/google/models/gemini-2.5-flash:generateContent";

fn request() -> ChatRequest {
    ChatRequest::new(
        "gemini-2.5-flash",
        vec![
            ChatMessage::text("system", "be brief"),
            ChatMessage::text("user", "hello"),
        ],
    )
}

fn style() -> UrlStyle {
    UrlStyle::Vertex {
        project: "my-proj".into(),
        location: "us-central1".into(),
        publisher: VertexPublisher::Google,
    }
}

fn vertex(api: &Loopback, auth: RequestAuth) -> GeminiProvider {
    let settings = ProviderSettings::new("gemini-2.5-flash", Some(api.url()))
        .with_url_style(style())
        .with_retry_delays(Vec::new());
    GeminiProvider::with_auth(settings, Some(auth)).unwrap()
}

fn body(request: &str) -> &str {
    request.split("\r\n\r\n").nth(1).unwrap()
}

#[tokio::test]
async fn a_vertex_request_addresses_the_publisher_model_with_a_bearer_token_and_no_api_key() {
    let api = serve(vec![Reply::json(200, REPLY)]);
    let provider = vertex(&api, RequestAuth::bearer("ya29.ready"));
    provider.complete(request()).await.unwrap();
    let seen = api.requests();
    assert_eq!(request_line(&seen[0]), format!("POST {PATH} HTTP/1.1"));
    assert_eq!(
        header(&seen[0], "authorization").as_deref(),
        Some("Bearer ya29.ready")
    );
    assert_eq!(header(&seen[0], "x-goog-api-key"), None);
}

#[tokio::test]
async fn the_vertex_body_equals_the_one_an_api_key_route_sends() {
    let vertex_api = serve(vec![Reply::json(200, REPLY)]);
    vertex(&vertex_api, RequestAuth::bearer("t"))
        .complete(request())
        .await
        .unwrap();
    let studio = serve(vec![Reply::json(200, REPLY)]);
    let settings =
        ProviderSettings::new("gemini-2.5-flash", Some(studio.url())).with_retry_delays(Vec::new());
    GeminiProvider::new(settings, Some("key-1"))
        .unwrap()
        .complete(request())
        .await
        .unwrap();
    let (vertex_seen, studio_seen) = (vertex_api.requests(), studio.requests());
    assert_eq!(body(&vertex_seen[0]), body(&studio_seen[0]));
    assert_eq!(
        request_line(&studio_seen[0]),
        "POST /models/gemini-2.5-flash:generateContent HTTP/1.1"
    );
    assert_eq!(
        header(&studio_seen[0], "x-goog-api-key").as_deref(),
        Some("key-1")
    );
    assert_eq!(header(&studio_seen[0], "authorization"), None);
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
async fn a_rejected_token_is_refreshed_once_and_the_cached_one_is_reused_after() {
    let tokens = serve(vec![
        Reply::json(200, &token("tok-1")),
        Reply::json(200, &token("tok-2")),
    ]);
    let api = serve(vec![
        Reply::json(401, "{}"),
        Reply::json(200, REPLY),
        Reply::json(200, REPLY),
    ]);
    let provider = vertex(
        &api,
        RequestAuth::token(Arc::new(adc_source(&tokens.url()))),
    );
    provider.complete(request()).await.unwrap();
    provider.complete(request()).await.unwrap();
    let sent = api.requests();
    let bearer = |index: usize| header(&sent[index], "authorization");
    assert_eq!(bearer(0).as_deref(), Some("Bearer tok-1"));
    assert_eq!(bearer(1).as_deref(), Some("Bearer tok-2"));
    assert_eq!(bearer(2).as_deref(), Some("Bearer tok-2"));
    assert_eq!(tokens.requests().len(), 2);
}

#[tokio::test]
async fn a_second_rejection_is_the_answer_and_a_failed_refresh_sends_nothing() {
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

    let tokens = serve(vec![Reply::json(400, "{\"error\":\"invalid_grant\"}")]);
    let api = serve(vec![Reply::json(200, REPLY)]);
    let provider = vertex(
        &api,
        RequestAuth::token(Arc::new(adc_source(&tokens.url()))),
    );
    let error = provider.complete(request()).await.unwrap_err();
    assert!(
        format!("{error}").contains("gcloud auth application-default login"),
        "{error}"
    );
    assert!(api.requests().is_empty());
    let _ = tokens.requests();
}

#[test]
fn a_vertex_route_without_project_or_location_does_not_build() {
    let settings = ProviderSettings::new("m", None).with_url_style(UrlStyle::Vertex {
        project: String::new(),
        location: "global".into(),
        publisher: VertexPublisher::Google,
    });
    assert!(GeminiProvider::with_auth(settings, Some(RequestAuth::bearer("t"))).is_err());
}

#[tokio::test]
async fn a_stated_quota_project_travels_as_x_goog_user_project_and_only_then() {
    let api = serve(vec![Reply::json(200, REPLY), Reply::json(200, REPLY)]);
    let settings = |quota: Option<&str>| {
        ProviderSettings::new("gemini-2.5-flash", Some(api.url()))
            .with_url_style(style())
            .with_quota_project(quota.map(str::to_owned))
            .with_retry_delays(Vec::new())
    };
    for quota in [Some("billing-proj"), None] {
        GeminiProvider::with_auth(settings(quota), Some(RequestAuth::bearer("t")))
            .unwrap()
            .complete(request())
            .await
            .unwrap();
    }
    let seen = api.requests();
    assert_eq!(
        header(&seen[0], "x-goog-user-project").as_deref(),
        Some("billing-proj")
    );
    assert_eq!(header(&seen[1], "x-goog-user-project"), None);
}

#[tokio::test]
async fn a_quota_project_that_is_not_a_project_id_is_never_sent() {
    let api = serve(vec![Reply::json(200, REPLY)]);
    let settings = ProviderSettings::new("gemini-2.5-flash", Some(api.url()))
        .with_url_style(style())
        .with_quota_project(Some("bad\r\nx-evil: 1".into()))
        .with_retry_delays(Vec::new());
    GeminiProvider::with_auth(settings, Some(RequestAuth::bearer("t")))
        .unwrap()
        .complete(request())
        .await
        .unwrap();
    let seen = api.requests();
    assert_eq!(header(&seen[0], "x-goog-user-project"), None);
    assert_eq!(header(&seen[0], "x-evil"), None);
}
