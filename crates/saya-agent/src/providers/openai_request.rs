//! The chat-completions request body: one wire shape for the native OpenAI
//! route and every OpenAI-compatible gateway.

use super::{
    quirks::Quirks,
    wire::{messages, tools},
};
use crate::{ChatRequest, ReasoningEffort, ResponseFormat};
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct OpenAiRequest {
    model: String,
    pub(super) messages: Vec<super::wire::WireMessage>,
    /// Omitted entirely when the surface composes no tool: an empty array is
    /// not a valid request, and a read-only job with no tool must still run.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<super::wire::WireTool>,
    stream: bool,
    /// Sampling temperature (configurable via `[ai].temperature`, default 0.1).
    /// Lower keeps answers concise and deterministic (fewer tokens/loops).
    temperature: f32,
    /// Per-response output-token ceiling. Sent as `max_completion_tokens`:
    /// `max_tokens` is deprecated and rejected by newer reasoning models,
    /// while `max_completion_tokens` covers visible output plus reasoning
    /// tokens on every model. Omitted when the operator configured no
    /// ceiling, so the model's own default applies.
    #[serde(skip_serializing_if = "Option::is_none")]
    max_completion_tokens: Option<u32>,
    /// Stable key derived from the **system message** so a caching gateway can
    /// reuse the prompt prefix across turns instead of reprocessing it each time.
    ///
    /// The key is the FNV-1a hash of the system message content. The system
    /// message is **session-stable by construction**: it is the fixed SAYA system
    /// prompt plus the assembled extra (connection descriptions, memory
    /// briefing, engine/dialect guidance, working guidance, answer contract) —
    /// all of which depend only on the session's connections and memory mode,
    /// never on a single turn. The per-turn last-SQL hint lives on the **user**
    /// turn (as a context block), so it never perturbs this key. Two requests
    /// that differ only in the user turn — a new question, a refined SQL hint —
    /// therefore share a key and let the gateway reuse the cached system prefix.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) prompt_cache_key: Option<String>,
    /// Ask the gateway for token counts on a trailing usage-only chunk.
    stream_options: StreamOptions,
    /// The OpenAI `response_format` spelling of [`ChatRequest::response_format`].
    /// Only present when the caller asked for JSON — omitted for `Text` so the
    /// default prose path is byte-identical to before this field existed
    /// (JSON mode is opt-in, extraction-call only).
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<ResponseFormatWire>,
    /// The OpenAI `reasoning_effort` spelling of [`ChatRequest::reasoning_effort`].
    /// Omitted for `Default` so the default path sends nothing and the endpoint's
    /// own configuration wins. Omitted for `Minimal` too: the `"minimal"` spelling
    /// is the one variant outside the `{low, medium, high}` set that the
    /// OpenAI-family wire spells, and it is not universally honoured — a
    /// Fireworks-backed gateway rejects `reasoning_effort: "minimal"` with HTTP
    /// 400 (databook-studio/saya-cli#56), which fails extraction every turn.
    /// The `ReasoningEffort` contract is that a provider which cannot honour a
    /// variant **drops it, never errors**, so `Minimal` is dropped on this wire
    /// and the endpoint's own (lowest) effort configuration wins. The
    /// `ChatRequest` still carries `Minimal`, so providers that do translate it
    /// (Ollama's `think: false`, Anthropic/Gemini's token budget) are unaffected.
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<&'static str>,
    /// OpenRouter's effort object, sent instead of `reasoning_effort` on that
    /// host. The route check is the same one replay uses.
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning: Option<OpenRouterReasoning>,
}

/// OpenRouter spells effort as `reasoning: {"effort": ...}`.
#[derive(Serialize)]
struct OpenRouterReasoning {
    effort: &'static str,
}

/// The OpenAI wire shape for `response_format`. Only `json_object` is emitted;
/// `text` is the gateway default, so it is never sent.
#[derive(Serialize)]
struct ResponseFormatWire {
    #[serde(rename = "type")]
    kind: &'static str,
}

#[derive(Serialize)]
struct StreamOptions {
    include_usage: bool,
}

impl OpenAiRequest {
    pub(super) fn from_request(
        request: ChatRequest,
        temperature: f32,
        max_output_tokens: Option<u32>,
        quirks: &Quirks,
    ) -> Self {
        // The cache key derives from the system message — the session-stable
        // prefix a gateway caches. See `prompt_cache_key` for why the system
        // message is stable across turns (the per-turn SQL hint rides the user
        // turn, never the system message).
        let prompt_cache_key = request
            .messages
            .iter()
            .find(|message| message.role == "system")
            .map(|message| fnv1a_hex(&message.content));
        let effort = match request.reasoning_effort {
            ReasoningEffort::Default | ReasoningEffort::Minimal => None,
            ReasoningEffort::Low => Some("low"),
            ReasoningEffort::Medium => Some("medium"),
            ReasoningEffort::High => Some("high"),
        };
        // A route whose quirk row says so takes the effort as its own object;
        // every other OpenAI-compatible route takes the flat spelling.
        let (reasoning_effort, reasoning) = if quirks.nested_reasoning_effort {
            (None, effort.map(|effort| OpenRouterReasoning { effort }))
        } else {
            (effort, None)
        };
        Self {
            model: request.model,
            messages: messages(request.messages, quirks.replay),
            tools: tools(request.tools),
            stream: true,
            temperature,
            max_completion_tokens: max_output_tokens,
            prompt_cache_key,
            stream_options: StreamOptions {
                include_usage: true,
            },
            response_format: match request.response_format {
                ResponseFormat::JsonObject => Some(ResponseFormatWire {
                    kind: "json_object",
                }),
                ResponseFormat::Text => None,
            },
            reasoning_effort,
            reasoning,
        }
    }
}

/// Deterministic FNV-1a hash (stable across processes, unlike the std hasher),
/// used to derive a stable prompt-cache key from the system prompt.
pub(super) fn fnv1a_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}
