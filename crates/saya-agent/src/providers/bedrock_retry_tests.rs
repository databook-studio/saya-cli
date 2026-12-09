//! Throttling is a retry class: a throttled or unavailable Bedrock request is
//! sent again on the provider's own backoff schedule, a request the service
//! refuses for its own faults is not, and a request still throttled after the
//! schedule is the transient class the loop retries on its own backoff.

use super::{
    BedrockProvider, ProviderSettings,
    bedrock_auth::BedrockAuth,
    bedrock_frame_fixture::event,
    loopback::{Reply, serve},
};
use crate::{ChatMessage, ChatProvider, ChatRequest, ProviderError};
use std::time::Duration;

fn ok() -> Reply {
    let body = [
        event(
            "contentBlockDelta",
            r#"{"contentBlockIndex":0,"delta":{"text":"done"}}"#,
        ),
        event("messageStop", r#"{"stopReason":"end_turn"}"#),
    ]
    .concat();
    Reply::bytes("application/vnd.amazon.eventstream", body)
}

fn provider(base: &str, delays: usize) -> BedrockProvider {
    let settings = ProviderSettings::new("amazon.nova-lite-v1:0", Some(base.to_owned()))
        .with_retry_delays(vec![Duration::from_millis(1); delays]);
    let auth = BedrockAuth::bearer("absk-test").unwrap();
    BedrockProvider::new(settings, "us-east-1", auth).unwrap()
}

fn request() -> ChatRequest {
    ChatRequest::new(
        "amazon.nova-lite-v1:0",
        vec![ChatMessage::text("user", "hi")],
    )
}

const THROTTLED: &str = r#"{"message":"Too many requests, please wait before trying again."}"#;

#[tokio::test]
async fn a_throttled_request_is_sent_again_on_the_backoff_schedule() {
    let server = serve(vec![
        Reply::json(429, THROTTLED),
        Reply::json(429, THROTTLED),
        ok(),
    ]);
    let response = provider(&server.url(), 2)
        .complete(request())
        .await
        .unwrap();
    assert_eq!(response.message.content, "done");
    assert_eq!(server.requests().len(), 3);
}

#[tokio::test]
async fn a_request_throttled_through_the_schedule_is_the_transient_class() {
    let server = serve((0..3).map(|_| Reply::json(429, THROTTLED)).collect());
    let error = provider(&server.url(), 2)
        .complete(request())
        .await
        .unwrap_err();
    assert!(matches!(error, ProviderError::Unavailable(_)), "{error:?}");
    assert!(
        !error.to_string().contains("Too many requests"),
        "no body echo"
    );
    assert_eq!(
        server.requests().len(),
        3,
        "one attempt plus the two retries"
    );
}

#[tokio::test]
async fn an_unavailable_service_is_retried_too() {
    let server = serve(vec![Reply::json(503, "{}"), ok()]);
    provider(&server.url(), 1)
        .complete(request())
        .await
        .unwrap();
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn a_request_the_service_refuses_for_its_own_fault_is_not_resent() {
    for status in [400, 403, 404] {
        let server = serve(vec![Reply::json(status, "{}")]);
        let error = provider(&server.url(), 2)
            .complete(request())
            .await
            .unwrap_err();
        assert!(
            matches!(error, ProviderError::Request(_)),
            "{status}: {error:?}"
        );
        assert_eq!(server.requests().len(), 1, "{status}");
    }
}

#[tokio::test]
async fn a_zero_length_schedule_means_one_attempt() {
    let server = serve(vec![Reply::json(429, THROTTLED)]);
    let error = provider(&server.url(), 0)
        .complete(request())
        .await
        .unwrap_err();
    assert!(matches!(error, ProviderError::Unavailable(_)), "{error:?}");
    assert_eq!(server.requests().len(), 1);
}
