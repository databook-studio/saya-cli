//! Which cloud routes the configuration in force can switch to as they are.
//!
//! One rule for `/provider` on every surface: a route that is already complete
//! (the check the missing-key line and doctor use) is switched to like any other
//! provider; one that is not opens the questions that complete it.

use saya_config::{ResolvedAi, SecretResolver};

use crate::setup::cloud_route::CloudChoice;

/// What a switch to a ready route sets on the session. Names and settings only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyRoute {
    pub route: CloudChoice,
    /// The wire protocol the session's provider becomes.
    pub provider: String,
    pub preset: Option<String>,
    pub endpoint: Option<String>,
    pub model: String,
}

/// The routes `ai` can switch to now, using the process environment.
pub(crate) fn ready_routes(runtime: &crate::config::runtime::RuntimeConfig) -> Vec<ReadyRoute> {
    ready_routes_with(&runtime.resolved.ai, &runtime.secret_resolver(), &|name| {
        std::env::var(name).ok()
    })
}

pub(crate) fn ready_routes_with(
    ai: &ResolvedAi,
    resolver: &dyn SecretResolver,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<ReadyRoute> {
    CloudChoice::ALL
        .into_iter()
        .filter_map(|route| ready(ai, route, resolver, env))
        .collect()
}

fn ready(
    ai: &ResolvedAi,
    route: CloudChoice,
    resolver: &dyn SecretResolver,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<ReadyRoute> {
    if route == CloudChoice::Bedrock {
        // The wire protocol with its table from `[ai.cloud]`, whatever provider
        // the config names: the earlier switch worked the same way.
        let overrides = super::turn_config::PromptOverrides {
            provider: Some(saya_config::AiProvider::Bedrock),
            ..Default::default()
        };
        let moved = super::turn_config::effective_ai(ai, &overrides);
        if moved.cloud.is_none()
            || super::missing_key::unavailable_with(&moved, resolver, env).is_some()
        {
            return None;
        }
        let on_bedrock = ai.provider == saya_config::AiProvider::Bedrock;
        return Some(ReadyRoute {
            route,
            provider: "bedrock".to_owned(),
            preset: None,
            endpoint: None,
            model: if on_bedrock {
                ai.model.clone()
            } else {
                saya_config::default_model(saya_config::AiProvider::Bedrock).to_owned()
            },
        });
    }
    // Azure and Vertex are presets: ready when the config itself is on the
    // route and complete.
    if ai.preset != Some(route.name()) {
        return None;
    }
    if super::missing_key::unavailable_with(ai, resolver, env).is_some() {
        return None;
    }
    Some(ReadyRoute {
        route,
        provider: ai.provider.as_str().to_owned(),
        preset: Some(route.name().to_owned()),
        endpoint: ai.base_url.clone(),
        model: ai.model.clone(),
    })
}

#[cfg(test)]
#[path = "cloud_ready_tests.rs"]
mod tests;
