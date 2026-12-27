use saya_agent::{
    AnthropicProvider, ChatProvider, GeminiProvider, OllamaProvider, OpenAiCompatibleProvider,
    OpenAiResponsesProvider, ProviderError, ProviderSettings,
};
use saya_config::{AiProvider, OpenAiApi, ResolvedAi, SecretResolver};

#[path = "provider_bedrock.rs"]
mod bedrock;
#[path = "provider_cloud.rs"]
mod cloud;
#[path = "provider_vertex.rs"]
pub(crate) mod vertex;

/// The one way to a provider: every request it sends is checked against the
/// spending limits and recorded, on `payer`'s account.
pub(crate) fn build(
    config: &ResolvedAi,
    resolver: &dyn SecretResolver,
    payer: crate::spending::Payer,
) -> Result<Box<dyn ChatProvider>, ProviderError> {
    let provider = build_with_env(config, resolver, &|name| std::env::var(name).ok())?;
    Ok(payer.meter(provider, config))
}

/// [`build`] with the environment lookup the routes read: the Bedrock region
/// and AWS credential chain (only when Bedrock is the provider chosen) and a
/// Vertex credential-file location, so a test passes its own lookup instead of
/// changing the process's.
fn build_with_env(
    config: &ResolvedAi,
    resolver: &dyn SecretResolver,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Box<dyn ChatProvider>, ProviderError> {
    let settings = ProviderSettings::new(config.model.clone(), config.base_url.clone())
        .with_temperature(config.temperature)
        .with_timeout(std::time::Duration::from_secs(config.timeout_seconds))
        .with_idle_timeout(std::time::Duration::from_secs(config.idle_timeout_seconds))
        .with_request_timeout(std::time::Duration::from_secs(
            config.request_timeout_seconds,
        ))
        .with_stall_timeout(std::time::Duration::from_secs(config.stall_timeout_seconds))?
        .with_max_output_tokens(config.max_output_tokens)
        .with_reasoning_effort(config.reasoning_effort.and_then(effort_for))
        .with_app_attribution(config.app_attribution)
        .with_retry_delays(
            config
                .retry_delays_ms
                .iter()
                .map(|ms| std::time::Duration::from_millis(*ms))
                .collect(),
        );
    if let Some(route) = cloud::route_of(config) {
        return cloud::build(route, config, resolver, settings, env);
    }
    match config.provider {
        AiProvider::Ollama => Ok(Box::new(OllamaProvider::new(settings)?)),
        AiProvider::Openai | AiProvider::OpenaiCompatible => {
            let key = config
                .api_key
                .as_ref()
                .map(|reference| resolver.resolve(reference))
                .transpose()
                .map_err(|_| ProviderError::configuration("API key unavailable"))?;
            let key = key.as_ref().map(|value| value.expose());
            match config.api {
                OpenAiApi::Chat => Ok(Box::new(OpenAiCompatibleProvider::new(settings, key)?)),
                OpenAiApi::Responses => Ok(Box::new(OpenAiResponsesProvider::new(settings, key)?)),
            }
        }
        AiProvider::Anthropic => {
            let key = config
                .api_key
                .as_ref()
                .map(|reference| resolver.resolve(reference))
                .transpose()
                .map_err(|_| ProviderError::configuration("API key unavailable"))?;
            Ok(Box::new(AnthropicProvider::new(
                settings,
                key.as_ref().map(|value| value.expose()),
            )?))
        }
        AiProvider::Gemini => {
            let key = config
                .api_key
                .as_ref()
                .map(|reference| resolver.resolve(reference))
                .transpose()
                .map_err(|_| ProviderError::configuration("API key unavailable"))?;
            Ok(Box::new(GeminiProvider::new(
                settings,
                key.as_ref().map(|value| value.expose()),
            )?))
        }
        AiProvider::Bedrock => bedrock::build(config, resolver, settings, env),
    }
}

/// The config spelling of an effort, as the agent's provider-neutral intent.
/// Two types rather than one because the layers point the other way: the
/// config crate must not depend on the agent crate, and the *settable* set is
/// narrower than the wire set (no `default`, no `minimal` — see
/// [`saya_config::ReasoningEffort`]). `adaptive` maps to `None`: no pinned
/// effort, so the loop's per-turn policy decides, exactly as when the key is
/// unset.
fn effort_for(effort: saya_config::ReasoningEffort) -> Option<saya_agent::ReasoningEffort> {
    match effort {
        saya_config::ReasoningEffort::Adaptive => None,
        saya_config::ReasoningEffort::Low => Some(saya_agent::ReasoningEffort::Low),
        saya_config::ReasoningEffort::Medium => Some(saya_agent::ReasoningEffort::Medium),
        saya_config::ReasoningEffort::High => Some(saya_agent::ReasoningEffort::High),
    }
}

/// The advice a provider that could not be reached is followed by. One
/// sentence, in one place: the turn body's own provider error says it, and so
/// does the failure-class table a job surface reads a run's failure through.
pub(crate) const PROVIDER_UNREACHABLE_ADVICE: &str =
    "next: start your AI provider, or run `saya config doctor` to check the endpoint and base_url.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spending::test_support::nobody;
    use saya_config::{ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput};
    use std::time::Duration;

    /// The retry schedule a provider built from `[ai]` config hands the loop.
    fn schedule_for(config: &str) -> Vec<Duration> {
        let input = ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(config).unwrap());
        let ai = saya_config::resolve(input).unwrap().ai;
        build(&ai, &MapSecretResolver::new(Vec::new()), nobody())
            .unwrap()
            .retry_delays()
    }

    #[test]
    fn configured_retry_delays_reach_the_built_provider_in_milliseconds() {
        assert_eq!(
            schedule_for("[ai]\nprovider = \"ollama\"\nretry_delays_ms = [100, 200, 300]\n"),
            vec![
                Duration::from_millis(100),
                Duration::from_millis(200),
                Duration::from_millis(300),
            ]
        );
    }

    #[test]
    fn an_unset_retry_schedule_builds_the_default_backoff() {
        assert_eq!(
            schedule_for("[ai]\nprovider = \"ollama\"\n"),
            vec![
                Duration::from_millis(500),
                Duration::from_millis(1000),
                Duration::from_millis(2000),
                Duration::from_millis(4000),
                Duration::from_millis(8000),
                Duration::from_millis(16000),
                Duration::from_millis(30000),
                Duration::from_millis(30000),
            ]
        );
    }

    /// The stall window a provider built from `[ai]` config hands the loop.
    fn stall_for(config: &str) -> Duration {
        let input = ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(config).unwrap());
        let ai = saya_config::resolve(input).unwrap().ai;
        build(&ai, &MapSecretResolver::new(Vec::new()), nobody())
            .unwrap()
            .stall_timeout()
    }

    #[test]
    fn the_configured_stall_window_reaches_the_built_provider() {
        assert_eq!(
            stall_for("[ai]\nprovider = \"ollama\"\nstall_timeout_seconds = 300\n"),
            Duration::from_secs(300)
        );
        assert_eq!(
            stall_for("[ai]\nprovider = \"ollama\"\n"),
            saya_agent::ProviderSettings::new("m", None).stall_timeout,
            "unset keeps the provider's own default"
        );
        for edge in [30, 600] {
            assert_eq!(
                stall_for(&format!(
                    "[ai]\nprovider = \"ollama\"\nstall_timeout_seconds = {edge}\n"
                )),
                Duration::from_secs(edge),
                "the config bound is the provider bound"
            );
        }
    }
}

#[cfg(test)]
#[path = "provider_api_tests.rs"]
mod api_tests;
#[cfg(test)]
#[path = "provider_bedrock_tests.rs"]
mod bedrock_tests;
#[cfg(test)]
#[path = "provider_cloud_tests.rs"]
mod cloud_tests;
#[cfg(test)]
#[path = "provider_preset_tests.rs"]
mod preset_tests;
#[cfg(test)]
#[path = "provider_vertex_sa_tests.rs"]
mod vertex_sa_tests;
#[cfg(test)]
#[path = "provider_vertex_tests.rs"]
mod vertex_tests;
