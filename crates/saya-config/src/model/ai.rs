use super::*;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiFile {
    /// A wire protocol name or a provider preset name.
    pub provider: Option<ProviderName>,
    /// Provider model name. Endpoint resolution bounds this value, including
    /// when an endpoint inherits it from `[ai]`.
    pub model: Option<String>,
    /// A cheaper model, on the same provider and endpoint as `model`, for side
    /// requests that summarise or extract and for helpers a type names
    /// `small`. Unset — the default — leaves every request on `model`.
    pub small_model: Option<String>,
    /// Provider base URL. Endpoint resolution bounds this value, including
    /// when an endpoint inherits it from `[ai]`.
    pub base_url: Option<String>,
    pub allow_data_sharing: Option<bool>,
    pub api_key: Option<SecretRef>,
    pub temperature: Option<f32>,
    /// Total budget for establishing a request or a non-streaming response.
    pub timeout_seconds: Option<u64>,
    /// Maximum silence between stream chunks before the provider is stalled.
    pub idle_timeout_seconds: Option<u64>,
    /// Total deadline for one model request, including a stream that keeps
    /// delivering chunks. The loop takes the smaller of this and the job's
    /// remaining wall clock.
    pub request_timeout_seconds: Option<u64>,
    /// Longest the stream may go without a content-bearing event before the
    /// request is cut as stalled and the turn retried, in seconds. Bounded
    /// 30..=600; unset keeps two minutes.
    pub stall_timeout_seconds: Option<u64>,
    /// Per-response output-token ceiling requested from the provider.
    pub max_output_tokens: Option<u32>,
    /// How hard the model is asked to think before it answers. Absent — the
    /// default — sends no effort field at all, so the endpoint's own
    /// configuration decides and the wire is unchanged from a saya without
    /// this setting. Set, every provider that can spell effort does:
    /// OpenAI-compatible `reasoning_effort`, Anthropic a thinking budget
    /// (adaptive thinking at `high`), Gemini a thinking-token budget, Ollama
    /// its `think` boolean.
    pub reasoning_effort: Option<crate::ReasoningEffort>,
    /// Whether an `openrouter.ai` request carries OpenRouter's app-attribution
    /// headers (`HTTP-Referer` and `X-Title`). On by default; `false` omits
    /// them. They are never sent to any other host, whatever this says.
    pub app_attribution: Option<bool>,
    /// The OpenAI request protocol: `chat` (chat completions, the default) or
    /// `responses`. Valid only for the `openai` and `openai_compatible`
    /// protocols; unset, a Responses-only model on the native OpenAI route
    /// picks `responses` and everything else `chat`.
    pub api: Option<crate::OpenAiApi>,
    /// Provider retry backoff in milliseconds, tried in order before the
    /// provider gives up. Absent keeps the default eight-entry schedule. An
    /// empty list means "do not retry" (one attempt, no sleeps). The list
    /// length is bounded at resolve time.
    pub retry_delays_ms: Option<Vec<u64>>,
    /// Ceiling on the approximate byte size of the conversation the agent loop
    /// assembles and sends to the provider. The loop trims under it (oldest
    /// tool results dropped, newest truncated with a marker) rather than abort.
    pub context_byte_budget: Option<usize>,
    /// The model's context window in tokens, as the user declares it. This is
    /// how a model the built-in table does not know — a private gateway serving
    /// a name of its own — gets a window at all. `None` defers to the table.
    pub context_window_tokens: Option<u64>,
    /// Whether the model accepts images in a user message, as the user declares
    /// it: how a gateway or local model the bundled table does not know (or
    /// knows differently) is stated. `None` defers to the table.
    pub accepts_images: Option<bool>,
    /// Your own price per million input tokens, in US dollars. Wins over the
    /// bundled list price, so a gateway user can state what they are charged.
    pub price_input_per_mtok: Option<f64>,
    /// Your own price per million output tokens, in US dollars.
    pub price_output_per_mtok: Option<f64>,
    /// Your own price per million cached input tokens, in US dollars.
    pub price_cached_input_per_mtok: Option<f64>,
    /// Show the model's chain-of-thought in the transcript. Off by default:
    /// thinking is verbose (measured at ~2x the answer length) and restates
    /// database contents in prose, so a user who did not ask for it must not
    /// get it. Display only — reasoning is never persisted regardless of this
    /// setting.
    pub show_thinking: Option<bool>,
    /// How context compaction behaves once the window fills: `auto`
    /// (summarise on crossing the compact threshold), `manual` (only an
    /// explicit `/compact`), or `off` (no automatic trigger and no context
    /// warning). Absent keeps `auto`. An ordinary setting like `show_thinking`:
    /// it shapes local working memory, never where traffic goes.
    pub compaction: Option<crate::CompactionMode>,
    /// Share of the known context window, in percent, at which the agent loop
    /// compacts the conversation. Absent keeps the 50% default. Only a known
    /// window (declared here or in the built-in table) supplies the token
    /// count; the byte budget remains the hard ceiling either way.
    pub compaction_trigger_percent: Option<u8>,
    /// Settings a cloud-hosted route needs beyond a base URL and a key
    /// (`[ai.cloud]`). Absent changes nothing.
    pub cloud: Option<crate::CloudFile>,
    /// Named endpoints a run's roles can bind to (`[[ai.endpoints]]`). Empty
    /// by default: an absent section changes nothing for anyone, and every
    /// role keeps the plain `[ai]` block through the `orchestrator` fallback
    /// at resolution.
    #[serde(default)]
    pub endpoints: Vec<EndpointFile>,
    /// Which declared endpoint serves the plan, build and side phases
    /// (`[ai.roles]`). Absent changes nothing.
    #[serde(default)]
    pub roles: crate::RolesFile,
    /// Whether a review follows a build turn on its own (`[ai.review]`).
    #[serde(default)]
    pub review: crate::ReviewFile,
    /// How a stuck turn reaches the escalate role (`[ai.escalation]`).
    #[serde(default)]
    pub escalation: crate::EscalationFile,
}

/// One `[[ai.endpoints]]` entry: a named endpoint a run's role can bind to.
///
/// The name is required — it is the key roles bind to. Unset fields inherit
/// the plain `[ai]` block at resolution, so an endpoint only overrides what
/// it declares (typically `base_url` and `api_key`); `name` never inherits.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndpointFile {
    /// The run-scoped endpoint name. The same shape the run contracts use,
    /// validated at resolution against `saya_types::is_name_shaped`.
    pub name: String,
    /// A wire protocol name or a provider preset name.
    pub provider: Option<ProviderName>,
    /// Provider model override; bounded at endpoint resolution.
    pub model: Option<String>,
    /// Provider base URL override; bounded at endpoint resolution.
    pub base_url: Option<String>,
    /// A reference (`{ env = ... }`), never an inline value — `SecretRef` is
    /// an untagged enum, so an inline string fails to parse with the
    /// `inline_secret_hint` diagnostic naming this endpoint.
    pub api_key: Option<SecretRef>,
    /// The OpenAI request protocol for this endpoint; see `[ai] api`.
    pub api: Option<crate::OpenAiApi>,
    /// One line saying what the endpoint is for, shown beside its name.
    /// Display only; bounded at resolution. Never put a secret here.
    pub description: Option<String>,
}
