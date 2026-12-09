//! The Responses API request body (`POST /v1/responses`), stateless.
//!
//! Stateless because the prompt carries database-derived context: every request
//! is `store: false` and resends its whole input, with no
//! `previous_response_id`. Reasoning continuity rides encrypted items; see
//! [`super::responses_replay`].

use super::{openai::fnv1a_hex, quirks::Quirks, responses_items};
use crate::{ChatRequest, ReasoningEffort, ResponseFormat, ToolDefinition};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Serialize)]
pub(super) struct ResponsesRequest {
    model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    instructions: Option<String>,
    input: Vec<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<FlatTool>,
    stream: bool,
    store: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    include: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_output_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning: Option<ReasoningWire>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prompt_cache_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<Value>,
}

#[derive(Serialize)]
struct ReasoningWire {
    #[serde(skip_serializing_if = "Option::is_none")]
    effort: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<&'static str>,
}

/// Responses tools are flat: no nested `function` object.
#[derive(Serialize)]
struct FlatTool {
    #[serde(rename = "type")]
    kind: &'static str,
    name: String,
    description: String,
    parameters: Value,
    strict: bool,
}

impl From<ToolDefinition> for FlatTool {
    fn from(tool: ToolDefinition) -> Self {
        Self {
            kind: "function",
            name: tool.name,
            description: tool.description,
            parameters: tool.parameters,
            strict: false,
        }
    }
}

impl ResponsesRequest {
    pub(super) fn from_request(
        request: ChatRequest,
        temperature: f32,
        max_output_tokens: Option<u32>,
        quirks: &Quirks,
    ) -> Self {
        // The cache key derives from the first system message, as on the chat
        // route, so a caching gateway sees one stable prefix per session.
        let prompt_cache_key = request
            .messages
            .iter()
            .find(|message| message.role == "system")
            .map(|message| fnv1a_hex(&message.content));
        let converted = responses_items::convert(request.messages, quirks.encrypted_reasoning);
        let effort = match request.reasoning_effort {
            ReasoningEffort::Default | ReasoningEffort::Minimal => None,
            ReasoningEffort::Low => Some("low"),
            ReasoningEffort::Medium => Some("medium"),
            ReasoningEffort::High => Some("high"),
        };
        let reasoning = match (quirks.encrypted_reasoning, effort) {
            (false, None) => None,
            (encrypted, effort) => Some(ReasoningWire {
                effort,
                summary: encrypted.then_some("auto"),
            }),
        };
        Self {
            model: request.model,
            instructions: converted.instructions,
            input: converted.input,
            tools: request.tools.into_iter().map(FlatTool::from).collect(),
            stream: true,
            store: false,
            include: if quirks.encrypted_reasoning {
                vec!["reasoning.encrypted_content"]
            } else {
                Vec::new()
            },
            max_output_tokens,
            reasoning,
            temperature: (!quirks.no_temperature).then_some(temperature),
            prompt_cache_key,
            text: match request.response_format {
                ResponseFormat::JsonObject => Some(json!({"format": {"type": "json_object"}})),
                ResponseFormat::Text => None,
            },
        }
    }

    pub(super) fn prompt_cache_key(&self) -> Option<&str> {
        self.prompt_cache_key.as_deref()
    }
}

#[cfg(test)]
#[path = "responses_request_tests.rs"]
mod tests;
