//! Doctor's cloud-route section: where each credential comes from, and which
//! setting is still missing. Names settings and reference labels, never a
//! value, and does no network or credential-file access.

use saya_config::{CloudRoute, ResolvedAi};

/// The lines for the route the configured preset names; none for a plain API.
pub(super) fn cloud_lines(ai: &ResolvedAi) -> Vec<String> {
    cloud_lines_with(ai, &|name| std::env::var(name).ok())
}

/// `cloud_lines` with the environment as a lookup, which the Bedrock region
/// and credential chain read.
pub(super) fn cloud_lines_with(
    ai: &ResolvedAi,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    if ai.provider == saya_config::AiProvider::Bedrock {
        return super::bedrock::lines(ai, env);
    }
    let route = ai
        .preset
        .and_then(saya_config::preset)
        .and_then(|row| row.cloud);
    route_lines(route, ai)
}

fn route_lines(route: Option<CloudRoute>, ai: &ResolvedAi) -> Vec<String> {
    let Some(route) = route else {
        return Vec::new();
    };
    let mut lines = route.credential_lines(ai.api_key.as_ref(), ai.cloud.as_ref());
    lines.extend(
        route
            .problems(ai.base_url.as_deref(), ai.cloud.as_ref())
            .into_iter()
            .map(|problem| format!("  ai cloud: {problem}")),
    );
    lines
}

#[cfg(test)]
#[path = "cloud_tests.rs"]
mod tests;
