//! The checks `config doctor --discover-local` adds: which local runtimes
//! answered on loopback, what they serve, and what a choice means for
//! database values. Facts from the discovery that was asked for, nothing
//! more; the readiness verdict never depends on them.

use super::{CheckStatus, DoctorTask, TaskCheck, TaskReadiness, check, check_hint};
use crate::local_models::{DATA_SHARING_NOTE, Found, ToolSupport, tool_note};

/// The most model ids a runtime's line names.
const NAMED_MODELS: usize = 8;

const CHOOSE_HINT: &str = "Run `saya setup` and answer yes to \"Use a local model\", or set \
    [ai] provider, base_url and model in your config.";

/// Runs `discover` and appends its checks only when the flag asked for it and
/// the task uses a model; otherwise nothing is probed.
pub(crate) fn add_local_checks(
    readiness: &mut TaskReadiness,
    task: DoctorTask,
    discover_local: bool,
    discover: impl FnOnce() -> Vec<Found>,
) {
    // The query task uses no model, so nothing is probed for it.
    #[cfg(feature = "databases")]
    let uses_a_model = task != DoctorTask::Query;
    #[cfg(not(feature = "databases"))]
    let uses_a_model = {
        let _ = task;
        true
    };
    if discover_local && uses_a_model {
        readiness.checks.extend(local_checks(&discover()));
    }
}

pub(crate) fn local_checks(found: &[Found]) -> Vec<TaskCheck> {
    if found.is_empty() {
        return vec![check(
            "local_models",
            CheckStatus::Ok,
            "no local model runtime answered on loopback (Ollama, LM Studio, llama.cpp, vLLM \
             on their default ports)",
        )];
    }
    let mut checks = Vec::new();
    for runtime in found {
        let names: Vec<&str> = runtime
            .models
            .iter()
            .take(NAMED_MODELS)
            .map(|model| model.id.as_str())
            .collect();
        let more = runtime.models.len().saturating_sub(NAMED_MODELS);
        let mut detail = format!(
            "{} at {}: {} model(s): {}",
            runtime.runtime.display(),
            runtime.base_url,
            runtime.models.len(),
            names.join(", ")
        );
        if more > 0 {
            detail.push_str(&format!(" (and {more} more)"));
        }
        if runtime.truncated {
            detail.push_str("; the list was cut at the entry cap");
        }
        checks.push(check_hint(
            "local_models",
            CheckStatus::Ok,
            detail,
            CHOOSE_HINT,
        ));
        if !runtime.runtime.is_ollama() {
            checks.push(check_hint(
                "local_data_sharing",
                CheckStatus::Warn,
                format!("{}: {DATA_SHARING_NOTE}", runtime.runtime.display()),
                "Set allow_data_sharing = true in [ai] only if you accept that.",
            ));
        }
        for model in &runtime.models {
            if model.tools == ToolSupport::Yes {
                continue;
            }
            let status = if model.tools == ToolSupport::No {
                CheckStatus::Warn
            } else {
                CheckStatus::Ok
            };
            if let Some(note) = tool_note(model) {
                checks.push(check("local_tools", status, note));
            }
        }
    }
    checks
}
