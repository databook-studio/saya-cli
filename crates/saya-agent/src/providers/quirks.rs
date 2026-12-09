//! The provider quirk table: every provider-, route- or model-specific request
//! behaviour, in one place, each with a recorded reason.
//!
//! A quirk is a deviation from what an OpenAI-compatible, text-only,
//! temperature-accepting endpoint takes. Request builders ask [`Quirks`] what
//! to do instead of testing a host or a model name themselves, so a failing
//! request can be traced to a row and a new provider's special case is one
//! row. Rows match on the wire protocol, the route (decided by the configured
//! base URL) and the model id, either exactly or by a documented family
//! prefix. `saya config doctor --task ai` lists the rows that apply through
//! [`provider_quirk_notes`].

use super::wire::ReplayShape;

#[path = "quirks_rows.rs"]
mod rows;

#[cfg(test)]
#[path = "quirks_tests.rs"]
mod tests;

/// The most notes the doctor listing carries.
pub const MAX_QUIRK_NOTES: usize = 8;

/// Where a request goes, decided by the configured base URL alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Route {
    /// No base URL: the protocol's own vendor endpoint.
    Native,
    /// A host that is exactly `openrouter.ai`.
    OpenRouter,
    /// Any other configured base URL: a gateway or a self-hosted endpoint.
    Compatible,
}

impl Route {
    fn of(base_url: Option<&str>) -> Self {
        let Some(url) = base_url else {
            return Self::Native;
        };
        let host = reqwest::Url::parse(url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned));
        if host.as_deref() == Some("openrouter.ai") {
            Self::OpenRouter
        } else {
            Self::Compatible
        }
    }
}

/// How a row selects model ids.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ModelMatch {
    /// Every model.
    Any,
    /// A published family: the trimmed, lower-cased id starts with a prefix.
    Family(&'static [&'static str]),
}

impl ModelMatch {
    fn matches(self, model: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Family(prefixes) => {
                let model = model.trim().to_ascii_lowercase();
                prefixes.iter().any(|prefix| model.starts_with(prefix))
            }
        }
    }
}

/// What a row changes on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Behaviour {
    /// How the previous assistant turn's reasoning is replayed.
    Replay(ReplayShape),
    /// Reasoning effort travels as a `reasoning` object, not a flat field.
    NestedReasoningEffort,
    /// The loop's routine `medium` effort uses adaptive thinking.
    AdaptiveMediumPolicy,
    /// Temperature is left out of an adaptive-thinking request.
    NoTemperatureWithAdaptive,
    /// OpenRouter's two app-attribution headers may be sent.
    AttributionHeaders,
    /// Temperature is left out of a Responses request.
    NoTemperature,
    /// A Responses request asks for encrypted reasoning back and a summary.
    EncryptedReasoning,
    /// A Converse request carries Claude's thinking budget in
    /// `additionalModelRequestFields`.
    BedrockThinking,
    /// A Converse request marks the system block and the last tool as
    /// cacheable with `cachePoint` blocks.
    BedrockCachePoints,
}

/// One row of the table.
pub(crate) struct Quirk {
    /// A stable identifier, unique in the table.
    pub id: &'static str,
    /// The wire protocol, or `None` for every protocol.
    pub protocol: Option<&'static str>,
    /// The routes the row covers; empty means every route.
    pub routes: &'static [Route],
    pub model: ModelMatch,
    pub behaviour: Behaviour,
    /// What the row does, in a short phrase for the doctor.
    pub summary: &'static str,
    /// Why, with the source the reason comes from.
    pub reason: &'static str,
}

impl Quirk {
    fn applies(&self, protocol: &str, route: Route, model: &str) -> bool {
        self.protocol.is_none_or(|own| own == protocol)
            && (self.routes.is_empty() || self.routes.contains(&route))
            && self.model.matches(model)
    }
}

/// A row that applies, as the doctor lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuirkNote {
    pub id: &'static str,
    pub summary: &'static str,
    pub reason: &'static str,
}

/// The behaviours that apply to one protocol, route and model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Quirks {
    pub replay: ReplayShape,
    pub nested_reasoning_effort: bool,
    pub adaptive_medium_policy: bool,
    pub no_temperature_with_adaptive: bool,
    pub attribution_headers: bool,
    pub no_temperature: bool,
    pub encrypted_reasoning: bool,
    pub bedrock_thinking: bool,
    pub bedrock_cache_points: bool,
}

impl Quirks {
    /// What every request does when no row applies. Reasoning is replayed in
    /// the DeepSeek spelling, the common one for compatible endpoints.
    const BASE: Self = Self {
        replay: ReplayShape::ReasoningContent,
        nested_reasoning_effort: false,
        adaptive_medium_policy: false,
        no_temperature_with_adaptive: false,
        attribution_headers: false,
        no_temperature: false,
        encrypted_reasoning: false,
        bedrock_thinking: false,
        bedrock_cache_points: false,
    };

    pub(crate) fn resolve(protocol: &str, base_url: Option<&str>, model: &str) -> Self {
        let route = Route::of(base_url);
        let mut resolved = Self::BASE;
        for row in rows::ROWS
            .iter()
            .filter(|row| row.applies(protocol, route, model))
        {
            match row.behaviour {
                Behaviour::Replay(shape) => resolved.replay = shape,
                Behaviour::NestedReasoningEffort => resolved.nested_reasoning_effort = true,
                Behaviour::AdaptiveMediumPolicy => resolved.adaptive_medium_policy = true,
                Behaviour::NoTemperatureWithAdaptive => {
                    resolved.no_temperature_with_adaptive = true;
                }
                Behaviour::AttributionHeaders => resolved.attribution_headers = true,
                Behaviour::NoTemperature => resolved.no_temperature = true,
                Behaviour::EncryptedReasoning => resolved.encrypted_reasoning = true,
                Behaviour::BedrockThinking => resolved.bedrock_thinking = true,
                Behaviour::BedrockCachePoints => resolved.bedrock_cache_points = true,
            }
        }
        resolved
    }
}

#[cfg(test)]
impl Quirks {
    /// The behaviour a request has on a route that replays reasoning in
    /// `replay`'s shape, as the table resolves it for the matching route.
    pub(crate) fn for_replay(replay: ReplayShape) -> Self {
        let url = match replay {
            ReplayShape::None => None,
            ReplayShape::ReasoningContent => Some("https://gateway.example/v1"),
            ReplayShape::OpenRouter => Some("https://openrouter.ai/api/v1"),
        };
        Self::resolve("openai", url, "test-model")
    }

    pub(crate) fn anthropic_native() -> Self {
        Self::resolve("anthropic", None, "test-model")
    }

    pub(crate) fn anthropic_openrouter() -> Self {
        Self::resolve(
            "anthropic",
            Some("https://openrouter.ai/api/v1"),
            "test-model",
        )
    }
}

/// The rows that apply to a configured provider and model, at most
/// [`MAX_QUIRK_NOTES`], in table order. Empty when none apply.
pub fn provider_quirk_notes(protocol: &str, base_url: Option<&str>, model: &str) -> Vec<QuirkNote> {
    let route = Route::of(base_url);
    rows::ROWS
        .iter()
        .filter(|row| row.applies(protocol, route, model))
        .take(MAX_QUIRK_NOTES)
        .map(|row| QuirkNote {
            id: row.id,
            summary: row.summary,
            reason: row.reason,
        })
        .collect()
}
