//! The Bedrock provider over a loopback server: the URL, the credential
//! headers and the body it really sends, and the stream it decodes.

use super::{
    BedrockProvider, ProviderSettings,
    bedrock_auth::BedrockAuth,
    bedrock_frame_fixture::{event, exception},
    loopback::{Reply, header, request_line, serve},
};
use crate::{
    CancellationToken, ChatMessage, ChatProvider, ChatRequest, ProviderError, ProviderEvent,
    TokenUsage,
};
use futures_util::StreamExt;
use serde_json::json;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

const MODEL: &str = "amazon.nova-lite-v1:0";
const SECRET: &str = "wJalrSECRETKEYVALUE0042";
const EVENTSTREAM: &str = "application/vnd.amazon.eventstream";
/// 2026-12-09T10:15:00Z, then a second later per call.
const START: u64 = 1_796_811_300;

fn answer(text: &str) -> Vec<u8> {
    let delta = json!({"contentBlockIndex": 0, "delta": {"text": text}}).to_string();
    [
        event("messageStart", r#"{"role":"assistant"}"#),
        event("contentBlockDelta", &delta),
        event("contentBlockStop", r#"{"contentBlockIndex":0}"#),
        event("messageStop", r#"{"stopReason":"end_turn"}"#),
        event(
            "metadata",
            r#"{"usage":{"inputTokens":12,"outputTokens":3,"totalTokens":15}}"#,
        ),
    ]
    .concat()
}

fn ok(text: &str) -> Reply {
    Reply::bytes(EVENTSTREAM, answer(text))
}

fn request() -> ChatRequest {
    ChatRequest::new(MODEL, vec![ChatMessage::text("user", "hello")])
}

fn settings(base: &str) -> ProviderSettings {
    ProviderSettings::new(MODEL, Some(base.to_owned()))
        .with_retry_delays(vec![Duration::from_millis(1)])
}

fn keys() -> BedrockAuth {
    BedrockAuth::keys("AKIDEXAMPLE", SECRET, None).unwrap()
}

fn provider(base: &str, auth: BedrockAuth) -> BedrockProvider {
    let ticks = AtomicU64::new(START);
    BedrockProvider::new(settings(base), "us-east-1", auth)
        .unwrap()
        .with_clock(move || ticks.fetch_add(1, Ordering::SeqCst))
}

async fn events(provider: &BedrockProvider) -> Vec<Result<ProviderEvent, ProviderError>> {
    let stream = provider
        .stream(request(), CancellationToken::new())
        .await
        .unwrap();
    stream.collect().await
}

#[tokio::test]
async fn a_signed_request_addresses_the_model_and_decodes_the_answer() {
    let server = serve(vec![ok("hi there")]);
    let response = provider(&server.url(), keys())
        .complete(request())
        .await
        .unwrap();
    assert_eq!(response.message.content, "hi there");
    assert_eq!(response.usage, Some(TokenUsage::new(12, 3)));
    let seen = server.requests();
    assert_eq!(
        request_line(&seen[0]),
        "POST /model/amazon.nova-lite-v1%3A0/converse-stream HTTP/1.1"
    );
    let authorization = header(&seen[0], "authorization").unwrap();
    assert!(
        authorization.starts_with(
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20261209/us-east-1/bedrock/aws4_request, \
             SignedHeaders=content-type;host;x-amz-date, Signature="
        ),
        "{authorization}"
    );
    assert_eq!(
        header(&seen[0], "x-amz-date").as_deref(),
        Some("20261209T101500Z")
    );
    assert_eq!(
        header(&seen[0], "content-type").as_deref(),
        Some("application/json")
    );
    assert!(
        !seen[0].contains(SECRET),
        "the secret key never goes on the wire"
    );
    let body: serde_json::Value =
        serde_json::from_str(seen[0].split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(body["messages"][0]["content"][0]["text"], "hello");
    assert!(body.get("stream").is_none() && body.get("model").is_none());
}

#[tokio::test]
async fn a_bedrock_api_key_is_a_bearer_token_without_a_signature() {
    let server = serve(vec![ok("x")]);
    let auth = BedrockAuth::bearer("ABSK-token-0042").unwrap();
    provider(&server.url(), auth)
        .complete(request())
        .await
        .unwrap();
    let seen = server.requests();
    assert_eq!(
        header(&seen[0], "authorization").as_deref(),
        Some("Bearer ABSK-token-0042")
    );
    assert_eq!(header(&seen[0], "x-amz-date"), None);
}

#[tokio::test]
async fn a_retry_is_signed_again_with_a_fresh_date() {
    let server = serve(vec![Reply::json(503, "{}"), ok("later")]);
    let response = provider(&server.url(), keys())
        .complete(request())
        .await
        .unwrap();
    assert_eq!(response.message.content, "later");
    let seen = server.requests();
    assert_eq!(seen.len(), 2);
    assert_eq!(
        header(&seen[0], "x-amz-date").as_deref(),
        Some("20261209T101500Z")
    );
    assert_eq!(
        header(&seen[1], "x-amz-date").as_deref(),
        Some("20261209T101501Z")
    );
    assert_ne!(
        header(&seen[0], "authorization"),
        header(&seen[1], "authorization")
    );
}

#[tokio::test]
async fn a_rejected_credential_is_a_value_free_error() {
    let body = format!("{{\"message\":\"bad {SECRET} for 123456789012\"}}");
    let server = serve(vec![Reply::json(403, &body)]);
    let error = provider(&server.url(), keys())
        .complete(request())
        .await
        .unwrap_err();
    let shown = format!("{error} {error:?}");
    assert!(shown.contains("403"), "{shown}");
    assert!(
        !shown.contains(SECRET) && !shown.contains("123456789012"),
        "{shown}"
    );
}

#[tokio::test]
async fn a_tool_call_streams_as_one_call_ahead_of_done() {
    let start = json!({"contentBlockIndex": 0,
        "start": {"toolUse": {"toolUseId": "tu_1", "name": "lookup"}}})
    .to_string();
    let delta = json!({"contentBlockIndex": 0,
        "delta": {"toolUse": {"input": "{\"q\":\"x\"}"}}})
    .to_string();
    let body = [
        event("contentBlockStart", &start),
        event("contentBlockDelta", &delta),
        event("messageStop", r#"{"stopReason":"tool_use"}"#),
        event(
            "metadata",
            r#"{"usage":{"inputTokens":1,"outputTokens":1}}"#,
        ),
    ]
    .concat();
    let server = serve(vec![Reply::bytes(EVENTSTREAM, body)]);
    let got = events(&provider(&server.url(), keys())).await;
    assert!(
        matches!(got.last(), Some(Ok(ProviderEvent::Done))),
        "{got:?}"
    );
    let calls = got
        .iter()
        .find_map(|event| match event {
            Ok(ProviderEvent::ToolCalls(calls)) => Some(calls.clone()),
            _ => None,
        })
        .expect("a tool call");
    assert_eq!(
        (calls[0].id.as_str(), calls[0].name.as_str()),
        ("tu_1", "lookup")
    );
    assert_eq!(calls[0].arguments, json!({"q": "x"}));
}

#[tokio::test]
async fn an_exception_frame_mid_stream_is_a_typed_error_after_the_text_so_far() {
    let delta = json!({"contentBlockIndex": 0, "delta": {"text": "part"}}).to_string();
    let body = [
        event("contentBlockDelta", &delta),
        exception("modelStreamErrorException", r#"{"message":"boom"}"#),
    ]
    .concat();
    let server = serve(vec![Reply::bytes(EVENTSTREAM, body)]);
    let got = events(&provider(&server.url(), keys())).await;
    assert!(matches!(got[0], Ok(ProviderEvent::TextDelta(_))));
    assert!(
        matches!(got[1], Err(ProviderError::Unavailable(_))),
        "{got:?}"
    );
    assert_eq!(got.len(), 2);
}

#[tokio::test]
async fn a_corrupt_frame_and_a_cut_body_are_refused() {
    let mut corrupt = answer("x");
    corrupt[20] ^= 0xFF;
    let server = serve(vec![Reply::bytes(EVENTSTREAM, corrupt)]);
    let got = events(&provider(&server.url(), keys())).await;
    assert_eq!(
        got.last().unwrap().as_ref().err(),
        Some(&ProviderError::InvalidResponse)
    );
    let whole = answer("x");
    let server = serve(vec![Reply::bytes(
        EVENTSTREAM,
        whole[..whole.len() / 3].to_vec(),
    )]);
    let got = events(&provider(&server.url(), keys())).await;
    assert!(got.last().unwrap().is_err(), "{got:?}");
}

#[tokio::test]
async fn a_body_without_a_stop_is_stream_ended() {
    let delta = json!({"contentBlockIndex": 0, "delta": {"text": "a"}}).to_string();
    let server = serve(vec![Reply::bytes(
        EVENTSTREAM,
        event("contentBlockDelta", &delta),
    )]);
    let got = events(&provider(&server.url(), keys())).await;
    assert_eq!(
        got.last().unwrap().as_ref().err(),
        Some(&ProviderError::StreamEnded)
    );
}

#[tokio::test]
async fn a_redirect_is_refused_and_never_replayed() {
    let server = serve(vec![Reply::json(307, "{}")]);
    let error = provider(&server.url(), keys())
        .complete(request())
        .await
        .unwrap_err();
    assert!(matches!(error, ProviderError::Request(_)), "{error:?}");
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn the_constructor_refuses_a_bad_region_and_unbounded_retries() {
    for region in ["", "US-EAST-1", "a.evil.example", "x:80"] {
        let built = BedrockProvider::new(settings("http://127.0.0.1:1"), region, keys());
        assert!(built.is_err(), "{region:?}");
    }
    let mut unbounded = settings("http://127.0.0.1:1");
    unbounded.retry_delays = vec![Duration::ZERO; 9];
    assert!(BedrockProvider::new(unbounded, "us-east-1", keys()).is_err());
    let provider =
        BedrockProvider::new(settings("http://127.0.0.1:1"), "us-east-1", keys()).unwrap();
    assert_eq!(provider.name(), "bedrock");
    assert!(provider.carries_user_images());
}
