//! Saya's messages and tools as a Bedrock Converse request body.
//!
//! The model id travels in the URL, not the body. Roles alternate strictly on
//! this API, so neighbours of one role are merged and a tool result rides the
//! user turn that follows the assistant's `toolUse`.

use super::{images, quirks::Quirks};
use crate::{ChatMessage, ChatRequest, ImageBlock, ReasoningEffort, ToolDefinition};
use serde_json::{Map, Value, json};

/// The ceiling sent with a thinking budget when the operator stated none:
/// Claude needs `maxTokens` above the budget, and the model default may not be.
const THINKING_MAX_TOKENS: u32 = 32_000;
/// The budget for the highest effort; the lower ones use the Anthropic table.
const HIGH_THINKING_BUDGET: u32 = 8192;
/// Claude refuses a budget below this.
const MIN_THINKING_BUDGET: u32 = 1024;
/// Converse refuses an empty text block, so an empty tool result says so.
const EMPTY_RESULT: &str = "(no output)";

pub(super) fn build_body(
    request: ChatRequest,
    max_tokens: Option<u32>,
    temperature: f32,
    quirks: &Quirks,
) -> Value {
    let mut system = Vec::new();
    let mut messages: Vec<Value> = Vec::new();
    for message in request.messages {
        if message.role == "system" {
            if !message.content.is_empty() {
                system.push(message.content);
            }
            continue;
        }
        let (role, blocks) = turn(message);
        if blocks.is_empty() {
            continue;
        }
        match messages.last_mut() {
            Some(last) if last["role"] == role => {
                if let Some(content) = last["content"].as_array_mut() {
                    content.extend(blocks);
                }
            }
            _ => messages.push(json!({"role": role, "content": blocks})),
        }
    }
    let mut body = Map::new();
    if !system.is_empty() {
        let mut blocks = vec![json!({"text": system.join("\n\n")})];
        if quirks.bedrock_cache_points {
            blocks.push(cache_point());
        }
        body.insert("system".into(), Value::Array(blocks));
    }
    body.insert("messages".into(), Value::Array(messages));
    if !request.tools.is_empty() {
        body.insert(
            "toolConfig".into(),
            tool_config(request.tools, quirks.bedrock_cache_points),
        );
    }
    let budget = quirks
        .bedrock_thinking
        .then(|| thinking_budget(request.reasoning_effort, max_tokens))
        .flatten();
    // Thinking rejects a modified temperature, and needs room above its budget.
    let ceiling = max_tokens.or(budget.map(|_| THINKING_MAX_TOKENS));
    let mut inference = Map::new();
    if let Some(ceiling) = ceiling {
        inference.insert("maxTokens".into(), json!(ceiling));
    }
    if budget.is_none() {
        inference.insert("temperature".into(), json!(temperature));
    }
    if !inference.is_empty() {
        body.insert("inferenceConfig".into(), Value::Object(inference));
    }
    if let Some(budget) = budget {
        body.insert(
            "additionalModelRequestFields".into(),
            json!({"thinking": {"type": "enabled", "budget_tokens": budget}}),
        );
    }
    Value::Object(body)
}

/// The thinking budget an effort asks for, held under the ceiling and above
/// the floor, or none when there is no room for one.
fn thinking_budget(effort: ReasoningEffort, max_tokens: Option<u32>) -> Option<u32> {
    let asked = match effort {
        ReasoningEffort::High => Some(HIGH_THINKING_BUDGET),
        other => super::anthropic_request::thinking_budget(other),
    }?;
    let ceiling = max_tokens.unwrap_or(THINKING_MAX_TOKENS);
    Some(asked.min(ceiling.saturating_sub(1))).filter(|budget| *budget >= MIN_THINKING_BUDGET)
}

/// Everything before this block, up to the model's minimum size, is cached.
fn cache_point() -> Value {
    json!({"cachePoint": {"type": "default"}})
}

fn tool_config(tools: Vec<ToolDefinition>, cache: bool) -> Value {
    let mut specs: Vec<Value> = tools
        .into_iter()
        .map(|tool| {
            json!({"toolSpec": {
                "name": tool.name,
                "description": tool.description,
                "inputSchema": {"json": tool.parameters},
            }})
        })
        .collect();
    // The tool list is the largest stable block, so one point after the last
    // tool covers it all.
    if cache {
        specs.push(cache_point());
    }
    json!({"tools": specs})
}

/// One Saya message as a Converse role and its content blocks.
fn turn(message: ChatMessage) -> (&'static str, Vec<Value>) {
    match message.role.as_str() {
        "assistant" => ("assistant", assistant_blocks(message)),
        "tool" => ("user", vec![tool_result(message)]),
        _ => {
            let mut blocks = image_blocks(&message.images);
            push_text(&mut blocks, &message.content);
            ("user", blocks)
        }
    }
}

fn push_text(blocks: &mut Vec<Value>, text: &str) {
    if !text.is_empty() {
        blocks.push(json!({"text": text}));
    }
}

fn assistant_blocks(message: ChatMessage) -> Vec<Value> {
    let mut blocks = Vec::new();
    // Claude accepts thinking back only as the signed block it issued.
    if let (Some(text), Some(signature)) = (
        message.reasoning.as_deref().filter(|text| !text.is_empty()),
        message.reasoning_signature.as_deref(),
    ) {
        blocks.push(json!({"reasoningContent": {"reasoningText": {
            "text": text, "signature": signature}}}));
    }
    push_text(&mut blocks, &message.content);
    for call in message.tool_calls {
        blocks.push(json!({"toolUse": {
            "toolUseId": call.id, "name": call.name, "input": call.arguments}}));
    }
    blocks
}

fn tool_result(message: ChatMessage) -> Value {
    let mut content = Vec::new();
    push_text(&mut content, &message.content);
    content.extend(image_blocks(&message.images));
    if content.is_empty() {
        content.push(json!({"text": EMPTY_RESULT}));
    }
    json!({"toolResult": {
        "toolUseId": message.tool_call_id.unwrap_or_default(),
        "content": content,
    }})
}

/// Image blocks for the formats Converse takes; any other format is named in
/// a note so the model learns the image did not arrive.
fn image_blocks(images: &[ImageBlock]) -> Vec<Value> {
    images
        .iter()
        .map(|image| match format(&image.media_type) {
            Some(format) => json!({"image": {
                "format": format, "source": {"bytes": image.data_base64}}}),
            None => json!({"text": images::unavailable_note(std::slice::from_ref(image)).trim()}),
        })
        .collect()
}

fn format(media_type: &str) -> Option<&'static str> {
    match media_type {
        "image/png" => Some("png"),
        "image/jpeg" | "image/jpg" => Some("jpeg"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        _ => None,
    }
}
