//! What a turn is configured with, and what can go wrong assembling one.
//!
//! The one home of these items: the turn flow in `runtime.rs` reads them and
//! so does every other front (`privacy_tests.rs` alone references them seven
//! times), which is why they are stated here once rather than re-exported from
//! the module that happens to run the turn.

use saya_config::{AiProvider, ResolvedAi, SecretRef};
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum AgentRuntimeError {
    #[error("{0}")]
    Provider(String),
    #[cfg(feature = "databases")]
    #[error("{0}")]
    Database(String),
    #[error("{0}")]
    Agent(String),
    #[error("{0}")]
    Configuration(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PromptOverrides {
    pub(crate) provider: Option<AiProvider>,
    pub(crate) model: Option<String>,
    pub(crate) allow_data_sharing: Option<bool>,
    pub(crate) profile: Option<String>,
    pub(crate) included_profiles: Vec<String>,
    /// The session's endpoint, when it has been bound. `endpoint_bound` keeps
    /// an explicit clear distinct from an unset one-shot override.
    pub(crate) endpoint: Option<String>,
    pub(crate) endpoint_bound: bool,
    /// The reasoning effort the session chose, over the configured one.
    pub(crate) reasoning_effort: Option<saya_config::ReasoningEffort>,
    /// The `[[ai.endpoints]]` entry the session's route belongs to (a phase's
    /// role endpoint): its key reference and protocol ride the request.
    pub(crate) endpoint_profile: Option<saya_config::ResolvedEndpoint>,
    /// The side role's endpoint the user chose over the configured one.
    pub(crate) side_endpoint: Option<String>,
}

/// Whether result rows may reach the provider when no endpoint URL is known.
/// This preserves the historical default for Ollama; callers with a resolved
/// endpoint should use [`query_data_allowed_for_endpoint`].
#[cfg(test)]
pub(crate) fn query_data_allowed(provider: AiProvider, allow_data_sharing: bool) -> bool {
    query_data_allowed_for_endpoint(provider, None, allow_data_sharing)
}

/// Whether result rows may reach the configured provider endpoint.
///
/// Ollama is local only when its endpoint is absent (the provider's own
/// localhost default) or unambiguously points at loopback. A malformed URL,
/// credentials, query, or fragment is not enough evidence to send database
/// values, so it fails closed. Explicit sharing always wins.
pub(crate) fn query_data_allowed_for_endpoint(
    provider: AiProvider,
    base_url: Option<&str>,
    allow_data_sharing: bool,
) -> bool {
    allow_data_sharing || is_local_endpoint(provider, base_url)
}

pub(crate) fn is_local_endpoint(provider: AiProvider, base_url: Option<&str>) -> bool {
    match provider {
        AiProvider::Ollama => base_url.is_none_or(|value| {
            let Ok(url) = url::Url::parse(value) else {
                return false;
            };
            if url.username() != ""
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return false;
            }
            let Some(host) = url.host_str() else {
                return false;
            };
            host.eq_ignore_ascii_case("localhost")
                || host
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|address| address.is_loopback())
        }),
        AiProvider::Openai
        | AiProvider::OpenaiCompatible
        | AiProvider::Anthropic
        | AiProvider::Gemini
        | AiProvider::Bedrock => false,
    }
}

/// The AI settings this turn actually runs with, after per-prompt overrides.
///
/// Changing provider clears `base_url`: a URL configured for one provider is
/// meaningless — and possibly wrong in a way that silently reaches the wrong
/// host — when pointed at another.
pub(crate) fn effective_ai(base: &ResolvedAi, overrides: &PromptOverrides) -> ResolvedAi {
    // A session on a named endpoint runs on that endpoint's route and key;
    // everything the session states next is relative to it.
    let on_endpoint = overrides
        .endpoint_profile
        .as_ref()
        .map(|endpoint| super::endpoint_ai::endpoint_ai(base, endpoint));
    let base = on_endpoint.as_ref().unwrap_or(base);
    let mut ai = base.clone();
    if let Some(provider) = overrides.provider {
        if ai.provider != provider {
            ai.base_url = None;
        }
        ai.provider = provider;
    }
    if overrides.endpoint_bound {
        ai.base_url = overrides.endpoint.clone();
        adopt_preset(&mut ai);
    }
    leave_preset(base, &mut ai);
    if let Some(model) = overrides.model.as_ref() {
        ai.model = model.clone();
    }
    if let Some(value) = overrides.allow_data_sharing {
        ai.allow_data_sharing = value;
    }
    if let Some(effort) = overrides.reasoning_effort {
        ai.reasoning_effort = Some(effort);
    }
    // The small model is a name on the configured endpoint: off that endpoint
    // side work falls back to the main model.
    let moved_route = ai.provider != base.provider || ai.base_url != base.base_url;
    if moved_route {
        ai.small_model = None;
    }
    ai.api = saya_config::api_after_override(
        ai.api,
        moved_route,
        ai.provider,
        ai.base_url.as_deref(),
        &ai.model,
    );
    ai
}

/// The preset row naming this protocol and endpoint, if any.
fn preset_row(ai: &ResolvedAi) -> Option<&'static saya_config::ProviderPreset> {
    saya_config::PRESETS.iter().find(|row| {
        AiProvider::parse(row.name).is_none()
            && row.protocol == ai.provider
            && ai.base_url.as_deref() == Some(row.base_url)
    })
}

/// A session that moved onto a named preset's endpoint (`/provider groq`, or
/// the same pick) runs with that preset's key. Without this the request would
/// carry the key of the provider the session left to a different host.
/// A config already on that preset keeps the key it states.
fn adopt_preset(ai: &mut ResolvedAi) {
    let Some(row) = preset_row(ai) else {
        return;
    };
    if ai.preset == Some(row.name) {
        return;
    }
    ai.preset = Some(row.name);
    ai.api_key = Some(SecretRef::Env {
        env: row.key_env.to_owned(),
    });
}

/// A key is stated for a provider, never for the session. When a session that
/// started on a preset moves to a different provider or endpoint that is not
/// that preset, the preset and its key (stated or conventional) are dropped
/// and the key is what a fresh config for the new protocol resolves to: the
/// vendor's conventional variable, or none. Configs that never named a preset
/// keep their key, as before.
fn leave_preset(base: &ResolvedAi, ai: &mut ResolvedAi) {
    let Some(started_on) = base.preset else {
        return;
    };
    let moved = ai.provider != base.provider || ai.base_url != base.base_url;
    // Another preset was adopted already, with its own key.
    if !moved || ai.preset != Some(started_on) {
        return;
    }
    if preset_row(ai).is_some_and(|row| row.name == started_on) {
        return;
    }
    ai.preset = None;
    ai.cloud = None;
    ai.api_key = saya_config::PRESETS
        .iter()
        .find(|row| AiProvider::parse(row.name) == Some(ai.provider))
        .map(|row| SecretRef::Env {
            env: row.key_env.to_owned(),
        });
}

#[cfg(feature = "databases")]
/// The next step a turn-assembly failure is followed by, when one is known.
///
/// An unresolvable secret reference is "what is configured did not work" — the
/// profile is there but its password is not. `init` cannot supply a secret, so
/// the next step is setting the env var (doctor lists the unresolved
/// references). Only the secret case is annotated; a genuine connection failure
/// is left untouched rather than given advice that might not fit. Applied at
/// the `prepare_turn` seam so every front surfaces it.
pub(crate) fn with_next_step(error: AgentRuntimeError) -> AgentRuntimeError {
    match error {
        AgentRuntimeError::Database(message)
            if message.contains("secret reference")
                && message.contains("could not be resolved") =>
        {
            AgentRuntimeError::Database(format!(
                "{message}\nnext: set the referenced environment variable (or add it to a \
                 .env.saya file passed with --env-file), then re-run; `saya config doctor` \
                 lists unresolved secrets."
            ))
        }
        other => other,
    }
}

#[cfg(test)]
#[path = "turn_config_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "turn_config_api_tests.rs"]
mod api_tests;
#[cfg(test)]
#[path = "turn_config_leave_tests.rs"]
mod leave_tests;
