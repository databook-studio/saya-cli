use super::{bedrock_request::build_body, quirks::Quirks};
use crate::{
    ChatMessage, ChatRequest, ImageBlock, LocalStateEffect, ReasoningEffort, ToolCall,
    ToolDefinition, ToolEffect,
};
use serde_json::{Value, json};

pub(super) const NOVA: &str = "amazon.nova-lite-v1:0";
pub(super) const CLAUDE: &str = "anthropic.claude-sonnet-4-5-20250929-v1:0";

fn tool(name: &str) -> ToolDefinition {
    ToolDefinition {
        name: name.into(),
        description: "desc".into(),
        read_only: true,
        parameters: json!({"type": "object", "properties": {"q": {"type": "string"}}}),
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

fn body(model: &str, messages: Vec<ChatMessage>, tools: Vec<ToolDefinition>) -> Value {
    body_with(model, messages, tools, ReasoningEffort::Default, None)
}

pub(super) fn body_with(
    model: &str,
    messages: Vec<ChatMessage>,
    tools: Vec<ToolDefinition>,
    effort: ReasoningEffort,
    max_tokens: Option<u32>,
) -> Value {
    let request = ChatRequest::new(model, messages)
        .with_tools(tools)
        .with_reasoning_effort(effort);
    build_body(
        request,
        max_tokens,
        0.1,
        &Quirks::resolve("bedrock", None, model),
    )
}

fn assistant_call(id: &str) -> ChatMessage {
    let mut message = ChatMessage::text("assistant", "");
    message.tool_calls = vec![ToolCall {
        id: id.into(),
        name: "lookup".into(),
        arguments: json!({"q": "x"}),
    }];
    message
}

fn tool_result(id: &str, text: &str) -> ChatMessage {
    let mut message = ChatMessage::text("tool", text);
    message.tool_call_id = Some(id.into());
    message
}

#[test]
fn a_plain_turn_maps_system_messages_and_inference_config() {
    let body = body(
        NOVA,
        vec![
            ChatMessage::text("system", "one"),
            ChatMessage::text("system", "two"),
            ChatMessage::text("user", "hi"),
            ChatMessage::text("assistant", "hello"),
            ChatMessage::text("user", "more"),
        ],
        vec![],
    );
    assert_eq!(
        body,
        json!({
            "system": [{"text": "one\n\ntwo"}],
            "messages": [
                {"role": "user", "content": [{"text": "hi"}]},
                {"role": "assistant", "content": [{"text": "hello"}]},
                {"role": "user", "content": [{"text": "more"}]},
            ],
            "inferenceConfig": {"temperature": 0.1f32},
        })
    );
}

#[test]
fn the_model_is_in_the_path_not_the_body_and_an_unset_ceiling_is_omitted() {
    let body = body(NOVA, vec![ChatMessage::text("user", "hi")], vec![]);
    assert!(body.get("modelId").is_none() && body.get("model").is_none());
    assert!(body["inferenceConfig"].get("maxTokens").is_none());
    let body = body_with(
        NOVA,
        vec![ChatMessage::text("user", "hi")],
        vec![],
        ReasoningEffort::Default,
        Some(777),
    );
    assert_eq!(body["inferenceConfig"]["maxTokens"], 777);
}

#[test]
fn tools_become_tool_specs_with_a_json_input_schema() {
    let body = body(
        NOVA,
        vec![ChatMessage::text("user", "hi")],
        vec![tool("lookup")],
    );
    assert_eq!(
        body["toolConfig"],
        json!({"tools": [{"toolSpec": {
            "name": "lookup",
            "description": "desc",
            "inputSchema": {"json": {"type": "object", "properties": {"q": {"type": "string"}}}},
        }}]})
    );
    let none = super::bedrock_request::build_body(
        ChatRequest::new(NOVA, vec![ChatMessage::text("user", "hi")]),
        None,
        0.1,
        &Quirks::resolve("bedrock", None, NOVA),
    );
    assert!(none.get("toolConfig").is_none());
}

#[test]
fn a_tool_round_trip_pairs_tool_use_with_tool_result_in_one_user_turn() {
    let body = body(
        NOVA,
        vec![
            ChatMessage::text("user", "go"),
            assistant_call("call_1"),
            tool_result("call_1", "rows"),
            tool_result("call_1", "more rows"),
        ],
        vec![tool("lookup")],
    );
    assert_eq!(
        body["messages"],
        json!([
            {"role": "user", "content": [{"text": "go"}]},
            {"role": "assistant", "content": [{"toolUse": {
                "toolUseId": "call_1", "name": "lookup", "input": {"q": "x"}}}]},
            {"role": "user", "content": [
                {"toolResult": {"toolUseId": "call_1", "content": [{"text": "rows"}]}},
                {"toolResult": {"toolUseId": "call_1", "content": [{"text": "more rows"}]}},
            ]},
        ])
    );
}

#[test]
fn text_and_tool_calls_share_an_assistant_turn_text_first() {
    let mut assistant = assistant_call("c1");
    assistant.content = "checking".into();
    let body = body(
        NOVA,
        vec![ChatMessage::text("user", "go"), assistant],
        vec![],
    );
    let blocks = &body["messages"][1]["content"];
    assert_eq!(blocks[0], json!({"text": "checking"}));
    assert!(blocks[1].get("toolUse").is_some());
}

#[test]
fn empty_text_is_never_sent_and_same_role_neighbours_merge() {
    let body = body(
        NOVA,
        vec![
            ChatMessage::text("user", "a"),
            ChatMessage::text("assistant", ""),
            ChatMessage::text("user", "b"),
        ],
        vec![],
    );
    assert_eq!(
        body["messages"],
        json!([{"role": "user", "content": [{"text": "a"}, {"text": "b"}]}])
    );
}

#[test]
fn an_empty_tool_result_still_sends_a_non_empty_text_block() {
    let body = body(
        NOVA,
        vec![
            ChatMessage::text("user", "go"),
            assistant_call("c1"),
            tool_result("c1", ""),
        ],
        vec![],
    );
    let result = &body["messages"][2]["content"][0]["toolResult"]["content"][0]["text"];
    assert!(!result.as_str().unwrap().is_empty());
}

fn image(media_type: &str) -> ImageBlock {
    ImageBlock {
        media_type: media_type.into(),
        data_base64: "QUJD".into(),
    }
}

#[test]
fn user_images_become_image_blocks_ahead_of_the_text() {
    let message = ChatMessage::text("user", "look").with_images(vec![image("image/png")]);
    let body = body(NOVA, vec![message], vec![]);
    assert_eq!(
        body["messages"][0]["content"],
        json!([
            {"image": {"format": "png", "source": {"bytes": "QUJD"}}},
            {"text": "look"},
        ])
    );
}

#[test]
fn image_formats_map_and_an_unsupported_one_becomes_a_note() {
    for (media, format) in [
        ("image/jpeg", "jpeg"),
        ("image/gif", "gif"),
        ("image/webp", "webp"),
    ] {
        let message = ChatMessage::text("user", "x").with_images(vec![image(media)]);
        let body = body(NOVA, vec![message], vec![]);
        assert_eq!(body["messages"][0]["content"][0]["image"]["format"], format);
    }
    let message = ChatMessage::text("user", "x").with_images(vec![image("image/tiff")]);
    let body = body(NOVA, vec![message], vec![]);
    let text = body["messages"][0]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("could not be sent"), "{text}");
    assert!(!body.to_string().contains("QUJD"), "the bytes are not sent");
}

#[test]
fn a_tool_result_carries_its_images_in_its_own_content() {
    let result = tool_result("c1", "shot").with_images(vec![image("image/png")]);
    let body = body(
        NOVA,
        vec![
            ChatMessage::text("user", "go"),
            assistant_call("c1"),
            result,
        ],
        vec![],
    );
    assert_eq!(
        body["messages"][2]["content"][0]["toolResult"]["content"],
        json!([
            {"text": "shot"},
            {"image": {"format": "png", "source": {"bytes": "QUJD"}}},
        ])
    );
}

#[test]
fn a_signed_reasoning_trace_is_replayed_as_reasoning_content() {
    let assistant = ChatMessage::text("assistant", "answer")
        .with_reasoning_trace(Some("plan".into()), Some("sig".into()));
    let body = body(
        CLAUDE,
        vec![ChatMessage::text("user", "q"), assistant],
        vec![],
    );
    assert_eq!(
        body["messages"][1]["content"],
        json!([
            {"reasoningContent": {"reasoningText": {"text": "plan", "signature": "sig"}}},
            {"text": "answer"},
        ])
    );
    let unsigned =
        ChatMessage::text("assistant", "answer").with_reasoning_trace(Some("plan".into()), None);
    let body = body_with(
        CLAUDE,
        vec![ChatMessage::text("user", "q"), unsigned],
        vec![],
        ReasoningEffort::Default,
        None,
    );
    assert_eq!(body["messages"][1]["content"], json!([{"text": "answer"}]));
}
