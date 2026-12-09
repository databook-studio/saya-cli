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
    let mut lines = route_lines(route, ai);
    lines.extend(vertex_lines(ai, &|name| std::env::var(name).ok()));
    lines
}

/// Vertex AI's credentials file: its path, never a read of it. Absent when a
/// ready token is stated, because the file is then not opened.
fn vertex_lines(ai: &ResolvedAi, env: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let is_vertex = ai
        .preset
        .and_then(saya_config::preset)
        .is_some_and(|row| row.cloud == Some(CloudRoute::Vertex));
    let ready = ai
        .cloud
        .as_ref()
        .is_some_and(|cloud| cloud.credentials.is_some());
    if !is_vertex || ready {
        return Vec::new();
    }
    let home = crate::agent::provider::vertex::home_of(env);
    match crate::agent::provider::vertex::adc_path(env, home.as_deref()) {
        Some(path) => vec![format!(
            "ai cloud: Application Default Credentials file {}",
            path.display()
        )],
        None => vec![
            "ai cloud: no Application Default Credentials location (no home directory)".to_owned(),
        ],
    }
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
