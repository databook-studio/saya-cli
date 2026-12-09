//! `ChatMessage` history to Responses `instructions` and `input` items.

use super::{
    images,
    responses_replay::{ReasoningItem, unpack},
};
use crate::{ChatMessage, ImageBlock, ToolCall};
use serde_json::{Value, json};

/// The system text and the ordered input items for one request.
pub(super) struct Converted {
    pub instructions: Option<String>,
    pub input: Vec<Value>,
}

/// Maps the history. System messages join into `instructions`; reasoning is
/// replayed only when `replay_reasoning` (the route returns encrypted items).
pub(super) fn convert(messages: Vec<ChatMessage>, replay_reasoning: bool) -> Converted {
    let mut system: Vec<String> = Vec::new();
    let mut input = Vec::with_capacity(messages.len());
    for message in messages {
        match message.role.as_str() {
            "system" => system.push(message.content),
            "assistant" => assistant_items(message, replay_reasoning, &mut input),
            "tool" => tool_items(message, &mut input),
            _ => input.push(user_item(&message.content, &message.images)),
        }
    }
    Converted {
        instructions: (!system.is_empty()).then(|| system.join("\n\n")),
        input,
    }
}

fn input_image(image: &ImageBlock) -> Value {
    json!({"type": "input_image", "image_url": images::data_url(image)})
}

fn user_item(text: &str, images: &[ImageBlock]) -> Value {
    let mut parts = vec![json!({"type": "input_text", "text": text})];
    parts.extend(images.iter().map(input_image));
    json!({"type": "message", "role": "user", "content": parts})
}

fn tool_items(message: ChatMessage, input: &mut Vec<Value>) {
    input.push(json!({
        "type": "function_call_output",
        "call_id": message.tool_call_id.unwrap_or_default(),
        "output": message.content,
    }));
    // A tool output carries text only, so an image rides a following user
    // item, as it does on the chat route.
    if !message.images.is_empty() {
        input.push(user_item(
            "[saya: the image from the tool result above]",
            &message.images,
        ));
    }
}

fn assistant_items(message: ChatMessage, replay_reasoning: bool, input: &mut Vec<Value>) {
    let has_follower = !message.content.is_empty() || !message.tool_calls.is_empty();
    // A reasoning item with no message or call after it is rejected, so it is
    // sent only ahead of one.
    if replay_reasoning && has_follower {
        // An unreplayable signature is omitted, never sent.
        let items = message
            .reasoning_signature
            .as_deref()
            .and_then(|signature| unpack(signature).ok())
            .unwrap_or_default();
        input.extend(items.iter().map(reasoning_item));
    }
    if !message.content.is_empty() {
        input.push(json!({
            "type": "message",
            "role": "assistant",
            "content": [{"type": "output_text", "text": message.content}],
        }));
    }
    input.extend(message.tool_calls.iter().map(call_item));
}

fn reasoning_item(item: &ReasoningItem) -> Value {
    json!({
        "type": "reasoning",
        "id": item.id,
        "summary": [],
        "encrypted_content": item.encrypted,
    })
}

fn call_item(call: &ToolCall) -> Value {
    json!({
        "type": "function_call",
        "call_id": call.id,
        "name": call.name,
        "arguments": call.arguments.to_string(),
    })
}
