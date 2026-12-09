use super::*;
use crate::{
    ChatMessage, ContextBlock, ImageBlock, LocalStateEffect, ToolCall, ToolDefinition, ToolEffect,
    history::build_messages,
    history_context::{CONTEXT_CLOSE, CONTEXT_OPEN},
};

fn tool() -> ToolDefinition {
    ToolDefinition {
        name: "schema_discovery".into(),
        description: "schema".into(),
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
    }
}

fn request(model: &str, messages: Vec<ChatMessage>) -> ChatRequest {
    ChatRequest {
        model: model.into(),
        messages,
        tools: vec![tool()],
        ..Default::default()
    }
}

fn body_of(request: ChatRequest) -> Value {
    let quirks = Quirks::resolve("openai_responses", None, &request.model);
    let body = ResponsesRequest::from_request(request, 0.1, Some(2048), &quirks);
    serde_json::to_value(body).unwrap()
}

fn call(id: &str) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: "schema_discovery".into(),
        arguments: json!({"table": "orders"}),
    }
}

fn assistant_with_calls(text: &str, calls: Vec<ToolCall>) -> ChatMessage {
    ChatMessage {
        tool_calls: calls,
        ..ChatMessage::text("assistant", text)
    }
}

fn tool_result(id: &str, text: &str) -> ChatMessage {
    ChatMessage {
        tool_call_id: Some(id.into()),
        ..ChatMessage::text("tool", text)
    }
}

#[test]
fn a_whole_turn_maps_to_the_documented_stateless_body() {
    let body = body_of(request(
        "gpt-5",
        vec![
            ChatMessage::text("system", "SYS"),
            ChatMessage::text("user", "list orders"),
            assistant_with_calls("looking", vec![call("call_1")]),
            tool_result("call_1", "ROWS"),
        ],
    ));
    let fnv = super::super::openai::fnv1a_hex("SYS");
    assert_eq!(
        body,
        json!({
            "model": "gpt-5",
            "instructions": "SYS",
            "input": [
                {"type": "message", "role": "user",
                 "content": [{"type": "input_text", "text": "list orders"}]},
                {"type": "message", "role": "assistant",
                 "content": [{"type": "output_text", "text": "looking"}]},
                {"type": "function_call", "call_id": "call_1",
                 "name": "schema_discovery", "arguments": "{\"table\":\"orders\"}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "ROWS"}
            ],
            "tools": [{"type": "function", "name": "schema_discovery",
                       "description": "schema", "parameters": {"type": "object"},
                       "strict": false}],
            "stream": true,
            "store": false,
            "include": ["reasoning.encrypted_content"],
            "max_output_tokens": 2048,
            "reasoning": {"summary": "auto"},
            "prompt_cache_key": fnv,
        })
    );
}

#[test]
fn system_messages_become_instructions_and_leave_the_input() {
    let body = body_of(request(
        "gpt-5",
        vec![
            ChatMessage::text("system", "ONE"),
            ChatMessage::text("system", "TWO"),
            ChatMessage::text("user", "q"),
        ],
    ));
    assert_eq!(body["instructions"], "ONE\n\nTWO");
    assert_eq!(body["input"].as_array().unwrap().len(), 1);
    let no_system = body_of(request("gpt-5", vec![ChatMessage::text("user", "q")]));
    assert!(no_system.get("instructions").is_none());
    assert!(no_system.get("prompt_cache_key").is_none());
}

#[test]
fn a_context_block_rides_a_user_item_never_the_instructions() {
    let block = ContextBlock {
        label: "database-contracts".into(),
        body: "CLAIM_SENTINEL_BODY_9f3a".into(),
        truncated: false,
    };
    let messages = build_messages(None, &[block], "real prompt", &[], 32 * 1024).unwrap();
    let body = body_of(request("gpt-5", messages));
    let instructions = body["instructions"].as_str().unwrap_or("");
    assert!(!instructions.contains("CLAIM_SENTINEL_BODY_9f3a"));
    assert!(!instructions.contains(CONTEXT_OPEN));
    let user_text: String = body["input"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["role"] == "user")
        .map(|item| item["content"][0]["text"].as_str().unwrap().to_owned())
        .collect();
    assert!(user_text.contains("CLAIM_SENTINEL_BODY_9f3a"));
    assert!(user_text.contains(CONTEXT_OPEN) && user_text.contains(CONTEXT_CLOSE));
}

#[test]
fn an_empty_tool_list_is_omitted() {
    let mut empty = request("gpt-5", vec![ChatMessage::text("user", "q")]);
    empty.tools.clear();
    assert!(body_of(empty).get("tools").is_none());
}

#[test]
fn an_assistant_turn_without_text_sends_only_its_calls() {
    let body = body_of(request(
        "gpt-5",
        vec![
            ChatMessage::text("user", "q"),
            assistant_with_calls("", vec![call("a"), call("b")]),
        ],
    ));
    let kinds: Vec<_> = body["input"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["message", "function_call", "function_call"]);
}

#[test]
fn effort_is_dropped_for_default_and_minimal_and_sent_otherwise() {
    for (effort, expected) in [
        (ReasoningEffort::Default, None),
        (ReasoningEffort::Minimal, None),
        (ReasoningEffort::Low, Some("low")),
        (ReasoningEffort::Medium, Some("medium")),
        (ReasoningEffort::High, Some("high")),
    ] {
        let mut asked = request("gpt-5", vec![ChatMessage::text("user", "q")]);
        asked.reasoning_effort = effort;
        let body = body_of(asked);
        assert_eq!(body["reasoning"]["summary"], "auto", "{effort:?}");
        match expected {
            Some(value) => assert_eq!(body["reasoning"]["effort"], value),
            None => assert!(body["reasoning"].get("effort").is_none(), "{effort:?}"),
        }
    }
}

#[test]
fn reasoning_models_omit_temperature_and_other_models_send_it() {
    for model in ["gpt-5", "o3-pro", "codex-mini-latest"] {
        let body = body_of(request(model, vec![ChatMessage::text("user", "q")]));
        assert!(body.get("temperature").is_none(), "{model}");
    }
    let plain = body_of(request("gpt-4.1", vec![ChatMessage::text("user", "q")]));
    assert_eq!(plain["temperature"], json!(0.1f32));
    assert!(plain.get("include").is_none());
    assert!(
        plain.get("reasoning").is_none(),
        "no reasoning extras on a plain model"
    );
}

#[test]
fn a_stated_effort_reaches_a_plain_model_without_the_reasoning_extras() {
    let mut asked = request("gpt-4.1", vec![ChatMessage::text("user", "q")]);
    asked.reasoning_effort = ReasoningEffort::High;
    let body = body_of(asked);
    assert_eq!(body["reasoning"], json!({"effort": "high"}));
    assert!(body.get("include").is_none());
}

#[test]
fn json_mode_is_text_format_json_object_and_prose_sends_nothing() {
    let mut json_mode = request("gpt-5", vec![ChatMessage::text("user", "q")]);
    json_mode.response_format = ResponseFormat::JsonObject;
    assert_eq!(
        body_of(json_mode)["text"],
        json!({"format": {"type": "json_object"}})
    );
    assert!(
        body_of(request("gpt-5", vec![ChatMessage::text("user", "q")]))
            .get("text")
            .is_none()
    );
}

#[test]
fn no_output_ceiling_is_left_out() {
    let req = request("gpt-5", vec![ChatMessage::text("user", "q")]);
    let quirks = Quirks::resolve("openai_responses", None, "gpt-5");
    let body =
        serde_json::to_value(ResponsesRequest::from_request(req, 0.1, None, &quirks)).unwrap();
    assert!(body.get("max_output_tokens").is_none());
}

#[path = "responses_request_input_tests.rs"]
mod input;

#[path = "responses_request_replay_tests.rs"]
mod replay;
