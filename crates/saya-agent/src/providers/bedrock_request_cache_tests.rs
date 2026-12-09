//! Prompt caching on Bedrock: a `cachePoint` after the system block and after
//! the last tool, only where the model family supports it.

use super::{
    bedrock_request_tests::{CLAUDE, NOVA, body_with},
    quirks::{Quirks, provider_quirk_notes},
};
use crate::{ChatMessage, ReasoningEffort, ToolDefinition};
use serde_json::{Value, json};

fn tools() -> Vec<ToolDefinition> {
    ["first", "second"]
        .into_iter()
        .map(|name| ToolDefinition {
            name: name.into(),
            description: "d".into(),
            read_only: true,
            parameters: json!({"type": "object"}),
            effect: crate::ToolEffect {
                database_data: false,
                external_side_effect: false,
                requires_approval: false,
                local_state: crate::LocalStateEffect::None,
            },
            concurrency: crate::ToolConcurrency::Serial,
            completion: None,
        })
        .collect()
}

fn body(model: &str) -> Value {
    body_with(
        model,
        vec![
            ChatMessage::text("system", "be brief"),
            ChatMessage::text("user", "hi"),
        ],
        tools(),
        ReasoningEffort::Default,
        None,
    )
}

fn cache_points(value: &Value) -> usize {
    match value {
        Value::Object(map) => map
            .iter()
            .map(|(key, inner)| usize::from(key == "cachePoint") + cache_points(inner))
            .sum(),
        Value::Array(items) => items.iter().map(cache_points).sum(),
        _ => 0,
    }
}

#[test]
fn claude_gets_a_cache_point_after_the_system_block_and_after_the_last_tool() {
    let body = body(CLAUDE);
    assert_eq!(
        body["system"],
        json!([{"text": "be brief"}, {"cachePoint": {"type": "default"}}])
    );
    let tools = body["toolConfig"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 3);
    assert!(tools[0].get("toolSpec").is_some() && tools[1].get("toolSpec").is_some());
    assert_eq!(tools[2], json!({"cachePoint": {"type": "default"}}));
    assert_eq!(cache_points(&body), 2, "well under the four-point cap");
}

#[test]
fn a_request_without_system_or_tools_carries_no_cache_point() {
    let body = body_with(
        CLAUDE,
        vec![ChatMessage::text("user", "hi")],
        vec![],
        ReasoningEffort::Default,
        None,
    );
    assert_eq!(cache_points(&body), 0);
}

#[test]
fn a_model_family_without_the_row_is_byte_identical_to_the_uncached_body() {
    let body = body(NOVA);
    assert_eq!(cache_points(&body), 0);
    assert_eq!(body["system"], json!([{"text": "be brief"}]));
    assert_eq!(body["toolConfig"]["tools"].as_array().unwrap().len(), 2);
}

#[test]
fn regional_claude_profiles_cache_and_other_protocols_never_do() {
    for model in [
        "us.anthropic.claude-sonnet-4-5-20250929-v1:0",
        "eu.anthropic.claude-haiku-4-5-20251001-v1:0",
    ] {
        assert!(
            Quirks::resolve("bedrock", None, model).bedrock_cache_points,
            "{model}"
        );
    }
    assert!(!Quirks::resolve("bedrock", None, NOVA).bedrock_cache_points);
    assert!(!Quirks::resolve("anthropic", None, CLAUDE).bedrock_cache_points);
}

#[test]
fn doctor_lists_the_cache_row_for_claude_and_not_for_nova() {
    let ids = |model| {
        provider_quirk_notes("bedrock", None, model)
            .into_iter()
            .map(|note| note.id)
            .collect::<Vec<_>>()
    };
    assert!(ids(CLAUDE).contains(&"bedrock-claude-cache-points"));
    assert!(ids(NOVA).is_empty());
}
