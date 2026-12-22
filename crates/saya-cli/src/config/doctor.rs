//! `config doctor` — checks what a plain file listing cannot: do secrets
//! resolve, what AI endpoint is configured, and is the selected profile
//! configured enough to try. It performs no network checks. Pure helpers are
//! separated so they are testable without a live environment.

use super::runtime::RuntimeConfig;

mod advice;
pub(crate) mod bedrock;
mod cloud;
mod details;
mod key_shadow;
mod notes;

use advice::{advice_lines, can_run_query};
use cloud::cloud_lines;
#[cfg(test)]
use details::parse_host_port;
#[cfg(feature = "databases")]
pub(crate) use details::profile_secrets;
use details::provider_lines;
#[cfg(feature = "databases")]
use details::secret_lines;
pub(crate) use details::{provider_endpoint, vertex_endpoint};
use key_shadow::key_shadow_lines;
use notes::{check_lines, host_commands_lines, ignored_override_lines, tools_deprecation_lines};
#[cfg(test)]
use saya_config::AiProvider;

#[cfg(test)]
#[path = "doctor/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "doctor/ignored_override_tests.rs"]
mod ignored_override_tests;

#[cfg(test)]
#[path = "doctor/key_shadow_tests.rs"]
mod key_shadow_tests;

#[cfg(test)]
#[path = "doctor/check_tests.rs"]
mod check_tests;

#[cfg(test)]
#[path = "doctor/host_commands_tests.rs"]
mod host_commands_tests;

#[cfg(test)]
#[path = "doctor/ignored_sections_tests.rs"]
mod ignored_sections_tests;

#[cfg(test)]
#[path = "doctor/tools_deprecation_tests.rs"]
mod tools_deprecation_tests;

#[path = "doctor/editor_bypass.rs"]
mod editor_bypass;
#[cfg(test)]
#[path = "doctor/editor_bypass_tests.rs"]
mod editor_bypass_tests;
#[cfg(test)]
#[path = "doctor/openai_api_tests.rs"]
mod openai_api_tests;
#[path = "doctor/roles.rs"]
mod roles;
#[cfg(test)]
#[path = "doctor/roles_tests.rs"]
mod roles_tests;
#[cfg(test)]
#[path = "doctor/small_model_tests.rs"]
mod small_model_tests;

/// A doctor diagnosis: the report lines and whether the setup can plausibly run
/// a query. `can_run_query` is false when nothing is configured or the selected
/// profile cannot connect (an unresolved secret); warnings stay true here, so a
/// missing cloud API key or an ignored project override does not by itself make
/// doctor fail.
pub(crate) struct DoctorReport {
    pub(crate) lines: Vec<String>,
    pub(crate) can_run_query: bool,
}

impl DoctorReport {
    /// 0 when the setup can run a query, 3 (connection/config) when it cannot.
    pub(crate) fn exit_code(&self) -> i32 {
        if self.can_run_query { 0 } else { 3 }
    }
}

/// The OpenAI protocol in use: named when it is the Responses API, and on an
/// Azure OpenAI route always (either protocol is available there).
fn api_lines(ai: &saya_config::ResolvedAi) -> Option<String> {
    let azure = ai
        .preset
        .and_then(saya_config::preset)
        .is_some_and(|row| row.cloud == Some(saya_config::CloudRoute::Azure));
    match (ai.api, azure) {
        (saya_config::OpenAiApi::Responses, true) => {
            Some("ai api: responses (Azure OpenAI Responses API, stateless)".to_owned())
        }
        (saya_config::OpenAiApi::Responses, false) => {
            Some("ai api: responses (OpenAI Responses API, stateless)".to_owned())
        }
        (saya_config::OpenAiApi::Chat, true) => {
            Some("ai api: chat completions (Azure OpenAI)".to_owned())
        }
        (saya_config::OpenAiApi::Chat, false) => None,
    }
}

pub(crate) fn report(runtime: &RuntimeConfig) -> DoctorReport {
    let mut lines = vec![
        format!("config file: {}", path(&runtime.config_path)),
        #[cfg(feature = "databases")]
        format!("connections file: {}", path(&runtime.connections_path)),
        #[cfg(feature = "databases")]
        format!("profiles: {}", runtime.connections.profiles.len()),
        #[cfg(feature = "databases")]
        format!(
            "selected profile: {}",
            runtime.resolved.profile_name.as_deref().unwrap_or("none")
        ),
    ];
    lines.extend(ignored_override_lines(
        &runtime.resolved.ignored_project_overrides,
    ));
    lines.extend(tools_deprecation_lines(
        runtime.resolved.tools.deprecation_notes(),
    ));
    lines.extend(host_commands_lines(&runtime.resolved.host_commands));
    lines.extend(check_lines(runtime.resolved.coding.check.as_ref()));
    lines.extend(super::limits_report::ignored_section_lines(runtime));
    #[cfg(feature = "databases")]
    let selected_unresolved = {
        let secret_report = secret_lines(runtime);
        lines.extend(secret_report.lines);
        secret_report.selected_unresolved
    };
    #[cfg(not(feature = "databases"))]
    let selected_unresolved = false;
    lines.extend(provider_lines(
        runtime.resolved.ai.provider,
        runtime.resolved.ai.base_url.as_deref(),
        runtime.resolved.ai.api_key.is_some(),
        runtime.resolved.ai.max_output_tokens,
        runtime.resolved.ai.reasoning_effort,
        runtime.resolved.ai.compaction,
    ));
    fix_vertex_endpoint(&mut lines, &runtime.resolved.ai);
    if let Some(small) = runtime.resolved.ai.small_model.as_deref() {
        lines.push(format!(
            "ai small_model: {small} (side summaries and `small` helpers)"
        ));
    }
    lines.extend(roles::lines(runtime));
    lines.extend(editor_bypass::lines(runtime));
    lines.extend(cloud_lines(&runtime.resolved.ai));
    lines.extend(api_lines(&runtime.resolved.ai));
    lines.extend(key_shadow_lines(
        &runtime.resolved.ai,
        &runtime.secret_values,
    ));
    if runtime.resolved.ai.preset.is_some() {
        lines.push(format!(
            "ai preset: {}",
            crate::agent::provider::vertex::provider_label(&runtime.resolved.ai)
        ));
    }
    lines.extend(super::limits_report::lines(runtime));
    lines.extend(advice_lines(runtime, selected_unresolved));
    DoctorReport {
        lines,
        can_run_query: can_run_query(runtime, selected_unresolved),
    }
}

/// The TUI's `/doctor` shows the report text; it does not consume the exit code.
pub(crate) fn summary(runtime: &RuntimeConfig) -> String {
    report(runtime).lines.join("\n")
}

fn path(value: &Option<std::path::PathBuf>) -> String {
    value
        .as_deref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "not found".into())
}

/// The Vertex route's endpoint line names the host the route contacts, not the
/// Gemini API's (the protocol it shares).
fn fix_vertex_endpoint(lines: &mut [String], ai: &saya_config::ResolvedAi) {
    let on_vertex = ai
        .preset
        .and_then(saya_config::preset)
        .is_some_and(|row| row.cloud == Some(saya_config::CloudRoute::Vertex));
    if !on_vertex {
        return;
    }
    if let Some(line) = lines
        .iter_mut()
        .find(|line| line.starts_with("configured endpoint:"))
    {
        *line = match vertex_endpoint(ai) {
            Some((host, port)) => format!("configured endpoint: {host}:{port}"),
            None => "configured endpoint: none (set ai.cloud.location)".to_owned(),
        };
    }
}
