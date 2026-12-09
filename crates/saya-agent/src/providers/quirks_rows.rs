use super::{Behaviour, ModelMatch, Quirk, ReplayShape, Route};

/// The model families that reason natively on the Responses API.
// VERIFY: re-check the prefixes against the provider's model list.
const RESPONSES_REASONING_FAMILIES: &[&str] = &["o1", "o3", "o4", "gpt-5", "codex-"];

/// Claude model ids on Bedrock: the bare vendor id and the regional or global
/// inference-profile spellings of it.
// VERIFY: re-check the profile prefixes against the Bedrock inference-profile list.
const CLAUDE_ON_BEDROCK: &[&str] = &[
    "anthropic.",
    "us.anthropic.",
    "eu.anthropic.",
    "apac.anthropic.",
    "global.anthropic.",
    "us-gov.anthropic.",
];

/// The table. Add a provider's special case as one row with its reason.
pub(super) const ROWS: &[Quirk] = &[
    Quirk {
        id: "openai-native-no-reasoning-replay",
        protocol: Some("openai"),
        routes: &[Route::Native],
        model: ModelMatch::Any,
        behaviour: Behaviour::Replay(ReplayShape::None),
        summary: "earlier reasoning is not sent back",
        reason: "the OpenAI chat endpoint rejects a `reasoning_content` field (OpenAI API reference)",
    },
    Quirk {
        id: "openai-o-series-no-reasoning-replay",
        protocol: Some("openai"),
        routes: &[Route::Compatible],
        model: ModelMatch::Family(&["o1", "o3", "o4"]),
        behaviour: Behaviour::Replay(ReplayShape::None),
        summary: "earlier reasoning is not sent back",
        reason: "o-series models reason natively and take no replayed reasoning (family prefix rule)",
    },
    Quirk {
        id: "openrouter-reasoning-replay",
        protocol: Some("openai"),
        routes: &[Route::OpenRouter],
        model: ModelMatch::Any,
        behaviour: Behaviour::Replay(ReplayShape::OpenRouter),
        summary: "earlier reasoning is sent as `reasoning` plus `reasoning_details`",
        reason: "OpenRouter's own two-field reasoning shape (OpenRouter reasoning-tokens guide)",
    },
    Quirk {
        id: "openrouter-nested-reasoning-effort",
        protocol: Some("openai"),
        routes: &[Route::OpenRouter],
        model: ModelMatch::Any,
        behaviour: Behaviour::NestedReasoningEffort,
        summary: "reasoning effort is sent as a `reasoning` object",
        reason: "OpenRouter rejects the flat `reasoning_effort` field (OpenRouter reasoning-tokens guide)",
    },
    Quirk {
        id: "anthropic-no-temperature-with-adaptive-thinking",
        protocol: Some("anthropic"),
        routes: &[],
        model: ModelMatch::Any,
        behaviour: Behaviour::NoTemperatureWithAdaptive,
        summary: "temperature is left out when adaptive thinking is on",
        reason: "thinking rejects a modified temperature (Anthropic extended-thinking guide)",
    },
    Quirk {
        id: "openrouter-anthropic-adaptive-medium",
        protocol: Some("anthropic"),
        routes: &[Route::OpenRouter],
        model: ModelMatch::Any,
        behaviour: Behaviour::AdaptiveMediumPolicy,
        summary: "the routine medium effort uses adaptive thinking",
        reason: "Saya policy: OpenRouter's Anthropic route takes the adaptive control for medium",
    },
    Quirk {
        id: "responses-no-temperature",
        protocol: Some("openai_responses"),
        routes: &[],
        model: ModelMatch::Family(RESPONSES_REASONING_FAMILIES),
        behaviour: Behaviour::NoTemperature,
        summary: "temperature is left out of the request",
        reason: "reasoning models reject a sampling temperature (OpenAI reasoning guide)",
    },
    Quirk {
        id: "responses-encrypted-reasoning",
        protocol: Some("openai_responses"),
        routes: &[],
        model: ModelMatch::Family(RESPONSES_REASONING_FAMILIES),
        behaviour: Behaviour::EncryptedReasoning,
        summary: "encrypted reasoning is requested and replayed statelessly",
        reason: "a stateless request keeps reasoning only through `reasoning.encrypted_content` (Responses guide)",
    },
    Quirk {
        id: "openrouter-attribution-headers",
        protocol: None,
        routes: &[Route::OpenRouter],
        model: ModelMatch::Any,
        behaviour: Behaviour::AttributionHeaders,
        summary: "app-attribution headers are sent unless `app_attribution` is off",
        reason: "OpenRouter attributes apps from `HTTP-Referer` and `X-Title` (OpenRouter app attribution docs)",
    },
    Quirk {
        id: "bedrock-claude-thinking",
        protocol: Some("bedrock"),
        routes: &[],
        model: ModelMatch::Family(CLAUDE_ON_BEDROCK),
        behaviour: Behaviour::BedrockThinking,
        summary: "thinking is a token budget in additionalModelRequestFields",
        reason: "Claude on Bedrock takes the Anthropic thinking object there (Bedrock extended-thinking guide)",
    },
    Quirk {
        id: "bedrock-claude-cache-points",
        protocol: Some("bedrock"),
        routes: &[],
        model: ModelMatch::Family(CLAUDE_ON_BEDROCK),
        behaviour: Behaviour::BedrockCachePoints,
        summary: "the system block and the last tool carry a cachePoint",
        reason: "Claude on Bedrock caches a prompt prefix at cachePoint blocks (Bedrock prompt-caching guide)",
    },
];
