use super::*;
use crate::providers::quirks::Quirks;
use crate::{ChatMessage, LocalStateEffect, ToolCall, ToolDefinition, ToolEffect};

#[test]
fn test_message_mapping_and_system_extraction() {
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![
            ChatMessage::text("system", "You are helpful."),
            ChatMessage {
                role: "assistant".into(),
                content: "".into(),
                tool_calls: vec![ToolCall {
                    id: "call_1".into(),
                    name: "get_weather".into(),
                    arguments: json!({"location": "London"}),
                }],
                tool_call_id: None,

                images: Vec::new(),
                reasoning: None,
                reasoning_signature: None,
            },
            ChatMessage {
                role: "tool".into(),
                content: "Rainy, 15C".into(),
                tool_calls: vec![],
                tool_call_id: Some("call_1".into()),

                images: Vec::new(),
                reasoning: None,
                reasoning_signature: None,
            },
            ChatMessage {
                role: "tool".into(),
                content: "Humidity 80%".into(),
                tool_calls: vec![],
                tool_call_id: Some("call_1".into()),

                images: Vec::new(),
                reasoning: None,
                reasoning_signature: None,
            },
        ],
        tools: vec![ToolDefinition {
            name: "get_weather".into(),
            description: "Get weather".into(),
            read_only: true,
            parameters: json!({"type": "object"}),
            effect: ToolEffect {
                database_data: false,
                external_side_effect: false,
                requires_approval: false,
                local_state: LocalStateEffect::None,
            },
            concurrency: crate::ToolConcurrency::Serial,
            completion: None,
        }],
        ..Default::default()
    };

    let body = build_body(
        request,
        1024,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );

    // `system` is serialized as a single-element array of text blocks (the
    // envelope that lets it carry a `cache_control` breakpoint); the block's
    // text is the same string the bare-string form produced.
    assert_eq!(body["system"][0]["type"], "text");
    assert_eq!(body["system"][0]["text"], "You are helpful.");
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 2);

    // Assistant message with tool_use block
    assert_eq!(messages[0]["role"], "assistant");
    let assistant_content = messages[0]["content"].as_array().unwrap();
    assert_eq!(assistant_content.len(), 1);
    assert_eq!(assistant_content[0]["type"], "tool_use");
    assert_eq!(assistant_content[0]["id"], "call_1");
    assert_eq!(assistant_content[0]["name"], "get_weather");
    assert_eq!(assistant_content[0]["input"]["location"], "London");

    // User message with two tool_result blocks
    assert_eq!(messages[1]["role"], "user");
    let user_content = messages[1]["content"].as_array().unwrap();
    assert_eq!(user_content.len(), 2);
    assert_eq!(user_content[0]["type"], "tool_result");
    assert_eq!(user_content[0]["tool_use_id"], "call_1");
    assert_eq!(user_content[0]["content"], "Rainy, 15C");
    assert_eq!(user_content[1]["type"], "tool_result");
    assert_eq!(user_content[1]["tool_use_id"], "call_1");
    assert_eq!(user_content[1]["content"], "Humidity 80%");

    // Tools present
    assert_eq!(body["tools"][0]["name"], "get_weather");
    assert_eq!(body["tools"][0]["input_schema"], json!({"type": "object"}));
}

/// Anthropic has no direct `response_format` equivalent (it shapes output
/// through tools), so this provider deliberately ignores the JSON hint and
/// never emits a `response_format` field — even when the caller asked for
/// `JsonObject`. Ignoring degrades to the existing behaviour (the prompt already
/// asks for JSON, `strip_markdown_fences` handles fences), never to an error
///. This test pins the "deliberately omits" decision so a
/// future change has to reconsider it consciously.
#[test]
fn json_hint_is_deliberately_omitted_from_anthropic_body() {
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![
            ChatMessage::text("system", "extract"),
            ChatMessage::text("user", "proposals"),
        ],
        tools: Vec::new(),
        response_format: crate::ResponseFormat::JsonObject,
        reasoning_effort: ReasoningEffort::Default,
    };
    let body = build_body(
        request,
        1024,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );
    assert!(
        body.get("response_format").is_none(),
        "anthropic must not emit response_format: {}",
        body
    );
}

/// Anthropic's effort lever is a thinking token budget. `Minimal` carries
/// `thinking: {type: "enabled", budget_tokens: 1024}` — the documented
/// `budget_tokens` minimum (each higher level doubles from that floor).
#[path = "thinking_tests.rs"]
mod thinking_tests;

#[path = "cache_tests.rs"]
mod cache_tests;

/// An image a tool result carried rides that result's own content blocks —
/// the shape Anthropic accepts — so the model sees the image where the result
/// is. A result with no image keeps the bare string content it always had.
#[test]
fn a_tool_result_image_rides_that_results_own_content_blocks() {
    let text = r#"{"content":"image/png, 70 bytes"}"#;
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![ChatMessage {
            role: "tool".into(),
            content: text.into(),
            tool_calls: vec![],
            tool_call_id: Some("call_1".into()),
            images: vec![crate::ImageBlock {
                media_type: "image/png".into(),
                data_base64: "AAAA".into(),
            }],
            reasoning: None,
            reasoning_signature: None,
        }],
        ..Default::default()
    };

    let body = build_body(
        request,
        1024,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );

    let result = &body["messages"][0]["content"][0];
    assert_eq!(result["type"], "tool_result");
    assert_eq!(result["tool_use_id"], "call_1");
    assert_eq!(result["content"][0]["type"], "text");
    assert_eq!(result["content"][0]["text"], text);
    assert_eq!(result["content"][1]["type"], "image");
    assert_eq!(result["content"][1]["source"]["type"], "base64");
    assert_eq!(result["content"][1]["source"]["media_type"], "image/png");
    assert_eq!(result["content"][1]["source"]["data"], "AAAA");
}

/// A signed thinking block is replayed first, then the reply it produced.
/// Anthropic accepts thinking back only with its signature, so both travel
/// together or not at all.
#[test]
fn a_signed_thinking_block_is_replayed_before_the_reply() {
    let assistant = ChatMessage {
        role: "assistant".into(),
        content: "answer".into(),
        tool_calls: vec![ToolCall {
            id: "call_1".into(),
            name: "get_weather".into(),
            arguments: json!({"location": "London"}),
        }],
        tool_call_id: None,
        images: Vec::new(),
        reasoning: Some("plan".into()),
        reasoning_signature: Some("sig-1".into()),
    };
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![ChatMessage::text("user", "weather?"), assistant],
        tools: Vec::new(),
        ..Default::default()
    };
    let body = build_body(
        request,
        4096,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );
    let content = body["messages"][1]["content"].as_array().unwrap();
    assert_eq!(content[0]["type"], "thinking");
    assert_eq!(content[0]["thinking"], "plan");
    assert_eq!(content[0]["signature"], "sig-1");
    assert_eq!(content[1]["type"], "text");
    assert_eq!(content[2]["type"], "tool_use");
}

/// A text-only assistant turn with a signature still uses the block form:
/// a bare string cannot carry the thinking block.
#[test]
fn a_signed_thinking_block_precedes_a_plain_text_reply() {
    let assistant = ChatMessage {
        role: "assistant".into(),
        content: "answer".into(),
        reasoning: Some("plan".into()),
        reasoning_signature: Some("sig-1".into()),
        ..Default::default()
    };
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![ChatMessage::text("user", "hello"), assistant],
        tools: Vec::new(),
        ..Default::default()
    };
    let body = build_body(
        request,
        4096,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );
    let content = body["messages"][1]["content"].as_array().unwrap();
    assert_eq!(content[0]["type"], "thinking");
    assert_eq!(content[1]["type"], "text");
    assert_eq!(content[1]["text"], "answer");
}

/// Without a signature the route keeps today's behaviour: the reasoning text
/// is never guessed back into a thinking block.
#[test]
fn thinking_without_a_signature_is_not_replayed() {
    let assistant = ChatMessage {
        role: "assistant".into(),
        content: "answer".into(),
        reasoning: Some("plan".into()),
        ..Default::default()
    };
    let request = ChatRequest {
        model: "claude-3-5-sonnet".into(),
        messages: vec![ChatMessage::text("user", "hello"), assistant],
        tools: Vec::new(),
        ..Default::default()
    };
    let body = build_body(
        request,
        4096,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    );
    assert_eq!(body["messages"][1]["content"], "answer");
}
