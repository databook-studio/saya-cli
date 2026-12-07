//! Effort and thinking on the Anthropic wire: budgets, adaptive thinking and
//! the omitted default.

use super::*;
use crate::providers::quirks::Quirks;

#[test]
fn minimal_effort_request_carries_thinking_budget_on_wire() {
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![ChatMessage::text("user", "extract")],
        tools: Vec::new(),
        reasoning_effort: ReasoningEffort::Minimal,
        ..Default::default()
    };
    let body = build_body(
        request,
        4096,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );
    assert_eq!(body["thinking"]["type"], "enabled");
    assert_eq!(body["thinking"]["budget_tokens"], 1024);
}

/// Anthropic rejects a request whose thinking budget is not strictly below
/// `max_tokens`, so the budget is capped to leave room rather than sent as
/// asked. Without this, the default 4096 ceiling makes `Medium` (4096) and
/// `High` (8192) invalid on every call.
#[test]
fn a_thinking_budget_stays_below_the_output_ceiling() {
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![ChatMessage::text("user", "think hard")],
        tools: Vec::new(),
        reasoning_effort: ReasoningEffort::Medium,
        ..Default::default()
    };
    let body = build_body(
        request,
        4096,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );
    let budget = body["thinking"]["budget_tokens"]
        .as_u64()
        .expect("a budget");
    assert!(
        budget < 4096,
        "budget {budget} must stay under max_tokens or Anthropic rejects the call"
    );
}

/// When the output ceiling leaves no room for Anthropic's 1024-token
/// minimum budget, asking for thinking at all would make the request
/// invalid — so the field is omitted and the call still works.
#[test]
fn no_thinking_field_when_the_ceiling_cannot_fit_the_minimum_budget() {
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![ChatMessage::text("user", "extract")],
        tools: Vec::new(),
        reasoning_effort: ReasoningEffort::Minimal,
        ..Default::default()
    };
    let body = build_body(
        request,
        1024,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );
    assert!(
        body.get("thinking").is_none(),
        "a ceiling with no room for the minimum budget must omit thinking: {body}"
    );
}

/// High effort is adaptive thinking plus an effort setting, with no temperature
/// and no fixed budget. A budget would bring back the long reasoning traces.
#[test]
fn high_effort_request_is_adaptive_thinking() {
    let request = ChatRequest {
        model: "glm-5.3-flash".into(),
        messages: vec![ChatMessage::text("user", "implement")],
        tools: Vec::new(),
        reasoning_effort: ReasoningEffort::High,
        ..Default::default()
    };
    let body = build_body(
        request,
        128_000,
        Some(1.0),
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );
    assert_eq!(body["thinking"]["type"], "adaptive");
    assert_eq!(body["output_config"]["effort"], "high");
    assert!(
        body.get("thinking")
            .and_then(|v| v.get("budget_tokens"))
            .is_none()
    );
    assert!(body.get("temperature").is_none());
}

/// The loop's adaptive policy uses the provider's own effort control for its
/// routine `low`: adaptive thinking with `output_config.effort: low`, and no
/// temperature. A `low` the operator pinned keeps the fixed budget (see the
/// provider integration test), because it is a stated level, not a hint.
#[test]
fn policy_low_request_is_adaptive_with_low_effort() {
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![ChatMessage::text("user", "continue")],
        tools: Vec::new(),
        reasoning_effort: ReasoningEffort::Low,
        ..Default::default()
    };
    let body = build_body(
        request,
        32_000,
        Some(1.0),
        EffortSource::Policy,
        &Quirks::anthropic_native(),
    );
    assert_eq!(body["thinking"], json!({"type": "adaptive"}));
    assert_eq!(body["output_config"], json!({"effort": "low"}));
    assert!(
        body.get("temperature").is_none(),
        "adaptive thinking rejects temperature: {body}"
    );
}

/// A `Default` effort request omits the `thinking` field entirely, so
/// the default path sends nothing and the endpoint's own configuration wins.
#[test]
fn default_effort_request_omits_thinking_on_wire() {
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![ChatMessage::text("user", "extract")],
        tools: Vec::new(),
        ..Default::default()
    };
    let body = build_body(
        request,
        1024,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );
    assert!(
        body.get("thinking").is_none(),
        "default effort must not emit thinking: {}",
        body
    );
}
