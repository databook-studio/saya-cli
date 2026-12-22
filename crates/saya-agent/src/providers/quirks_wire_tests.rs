//! Each quirk row, observed in the body a request builder produces from the
//! settings a user would configure.

use super::{OpenAiRequest, ProviderSettings};
use crate::providers::anthropic_request;
use crate::{ChatMessage, ChatRequest, ReasoningEffort};
use serde_json::{Value, json};

const OPENROUTER: &str = "https://openrouter.ai/api/v1";

fn openai_body(model: &str, base: Option<&str>) -> Value {
    let settings = ProviderSettings::new(model, base.map(str::to_owned));
    let request = ChatRequest {
        model: model.into(),
        messages: vec![
            ChatMessage::text("user", "why?"),
            ChatMessage::text("assistant", "because").with_reasoning(Some("because X".into())),
        ],
        reasoning_effort: ReasoningEffort::High,
        ..Default::default()
    };
    let body = OpenAiRequest::from_request(request, 0.1, None, &settings.quirks("openai"));
    serde_json::to_value(&body).expect("serializes")
}

fn anthropic_body(base: Option<&str>, effort: ReasoningEffort) -> Value {
    let settings = ProviderSettings::new("claude-test", base.map(str::to_owned));
    let quirks = settings.quirks("anthropic");
    let request = ChatRequest {
        model: "claude-test".into(),
        messages: vec![ChatMessage::text("user", "hello")],
        reasoning_effort: effort,
        ..Default::default()
    };
    let source = anthropic_request::EffortSource::Policy;
    anthropic_request::build_body(request, 32_000, Some(0.1), source, &quirks)
}

#[test]
fn row_openai_native_sends_no_reasoning_back() {
    let body = openai_body("gpt-5", None);
    assert!(body["messages"][1].get("reasoning_content").is_none());
    assert_eq!(body["reasoning_effort"], "high");
}

#[test]
fn row_openai_o_series_sends_no_reasoning_back_through_a_gateway() {
    let body = openai_body("o3-mini", Some("https://gateway.example/v1"));
    assert!(body["messages"][1].get("reasoning_content").is_none());
}

#[test]
fn a_plain_compatible_route_has_no_quirk_and_replays_reasoning_content() {
    let body = openai_body("deepseek-chat", Some("https://gateway.example/v1"));
    assert_eq!(body["messages"][1]["reasoning_content"], "because X");
    assert_eq!(body["reasoning_effort"], "high");
}

#[test]
fn rows_openrouter_replay_and_effort_use_the_routes_own_shapes() {
    let body = openai_body("deepseek/deepseek-chat", Some(OPENROUTER));
    assert_eq!(body["messages"][1]["reasoning"], "because X");
    assert!(body["messages"][1].get("reasoning_content").is_none());
    assert_eq!(body["reasoning"], json!({"effort": "high"}));
    assert!(body.get("reasoning_effort").is_none());
}

#[test]
fn row_anthropic_adaptive_thinking_drops_temperature() {
    let body = anthropic_body(None, ReasoningEffort::High);
    assert_eq!(body["thinking"], json!({"type": "adaptive"}));
    assert!(body.get("temperature").is_none());
}

#[test]
fn row_openrouter_anthropic_medium_policy_is_adaptive_and_native_is_not() {
    let routed = anthropic_body(Some(OPENROUTER), ReasoningEffort::Medium);
    assert_eq!(routed["thinking"], json!({"type": "adaptive"}));
    let native = anthropic_body(None, ReasoningEffort::Medium);
    assert_eq!(native["thinking"]["type"], "enabled");
}

/// An unstated effort sends nothing on the OpenRouter route: neither the
/// `reasoning` object nor the flat field; a stated one is the object only.
#[test]
fn openrouter_sends_no_effort_when_none_is_stated_and_the_object_when_it_is() {
    let body = |effort| {
        let settings = ProviderSettings::new("m", Some(OPENROUTER.to_owned()));
        let request = ChatRequest {
            model: "m".into(),
            messages: vec![ChatMessage::text("user", "hi")],
            reasoning_effort: effort,
            ..Default::default()
        };
        let built = OpenAiRequest::from_request(request, 0.1, None, &settings.quirks("openai"));
        serde_json::to_value(&built).expect("serializes")
    };
    let none = body(ReasoningEffort::Default);
    assert!(none.get("reasoning").is_none() && none.get("reasoning_effort").is_none());
    let low = body(ReasoningEffort::Low);
    assert_eq!(low["reasoning"], json!({"effort": "low"}));
    assert!(low.get("reasoning_effort").is_none());
}
