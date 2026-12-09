use super::{
    bedrock_request_tests::{CLAUDE, NOVA, body_with},
    quirks::Quirks,
};
use crate::{ChatMessage, ReasoningEffort};
use serde_json::json;

#[test]
fn claude_thinking_uses_the_anthropic_budget_and_drops_temperature() {
    let user = || vec![ChatMessage::text("user", "q")];
    for (effort, budget) in [
        (ReasoningEffort::Minimal, 1024),
        (ReasoningEffort::Low, 2048),
        (ReasoningEffort::Medium, 4096),
        (ReasoningEffort::High, 8192),
    ] {
        let body = body_with(CLAUDE, user(), vec![], effort, None);
        assert_eq!(
            body["additionalModelRequestFields"],
            json!({"thinking": {"type": "enabled", "budget_tokens": budget}}),
            "{effort:?}"
        );
        assert!(body["inferenceConfig"].get("temperature").is_none());
        assert_eq!(body["inferenceConfig"]["maxTokens"], 32_000);
    }
    let body = body_with(CLAUDE, user(), vec![], ReasoningEffort::Default, None);
    assert!(body.get("additionalModelRequestFields").is_none());
    assert!(body["inferenceConfig"].get("temperature").is_some());
}

#[test]
fn the_thinking_budget_stays_below_the_ceiling_and_other_models_get_none() {
    let user = || vec![ChatMessage::text("user", "q")];
    let body = body_with(CLAUDE, user(), vec![], ReasoningEffort::Medium, Some(2000));
    assert_eq!(
        body["additionalModelRequestFields"]["thinking"]["budget_tokens"],
        1999
    );
    let body = body_with(CLAUDE, user(), vec![], ReasoningEffort::Medium, Some(1000));
    assert!(
        body.get("additionalModelRequestFields").is_none(),
        "no room"
    );
    let body = body_with(NOVA, user(), vec![], ReasoningEffort::High, None);
    assert!(body.get("additionalModelRequestFields").is_none());
    assert!(body["inferenceConfig"].get("temperature").is_some());
}

#[test]
fn regional_inference_profile_ids_of_claude_get_the_thinking_row() {
    for model in [
        "us.anthropic.claude-sonnet-4-5-20250929-v1:0",
        "eu.anthropic.claude-sonnet-4-5-20250929-v1:0",
        "global.anthropic.claude-sonnet-4-5-20250929-v1:0",
    ] {
        assert!(
            Quirks::resolve("bedrock", None, model).bedrock_thinking,
            "{model}"
        );
    }
    assert!(!Quirks::resolve("bedrock", None, NOVA).bedrock_thinking);
    assert!(!Quirks::resolve("bedrock", None, "us.amazon.nova-pro-v1:0").bedrock_thinking);
    assert!(!Quirks::resolve("anthropic", None, CLAUDE).bedrock_thinking);
}
