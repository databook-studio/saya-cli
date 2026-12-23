//! The one classification table for reload planning, keyed by the diagnostics
//! field names. Authority-sensitive settings are never applied to a running
//! session, and an unknown field defaults to pending (safe). A new
//! `ResolvedDiagnostics` field must land here consciously — the drift guard
//! in `reload_tests.rs` fails otherwise.

use super::plan::{ChangeLine, ReloadPlan};
use crate::config::runtime::RuntimeConfig;
use crate::interactive::SessionState;

/// What a changed setting may do to a running session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Live,
    /// A session-level copy shadows the runtime value; re-seed only when the
    /// user never overrode it.
    Reseedable(ReseedTarget),
    Authority,
    NextSession,
    /// Not in the table: pending is the safe default.
    Unrecognised,
}

/// Which session-level copy a reseedable key shadows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReseedTarget {
    Provider,
    Model,
    Profile,
    Endpoint,
}

pub(crate) const CLASS_TABLE: &[(&str, Class)] = &[
    ("allow_data_sharing", Class::Authority),
    ("api_key_reference", Class::Live),
    // The provider is rebuilt from the swapped runtime before the next turn,
    // so the next request observes the opt-out.
    ("app_attribution", Class::Live),
    ("base_url", Class::Reseedable(ReseedTarget::Endpoint)),
    // A cloud route is its preset and its `[ai.cloud]` table: the provider is
    // built from the swapped runtime before the next turn, which reads both —
    // the same footing as `api_key_reference` — so they are live.
    ("preset", Class::Live),
    ("cloud", Class::Live),
    ("candidates", Class::Live),
    // The `[agents]` settings and the `[limits.job]` ceilings are read when
    // a coding job is created or resumed — never by the running REPL — and
    // `/reload` swaps the runtime handle before the next line, so the next job
    // in this session observes them: live, with nothing pending and no restart
    // owed.
    ("agents", Class::Live),
    ("agents_max_children", Class::Live),
    ("agents_max_background", Class::Live),
    ("agents_max_concurrent_model_requests", Class::Live),
    ("job_automatic_lsp_profile", Class::Live),
    ("job_extensions", Class::Live),
    ("job_check", Class::Live),
    ("job_program_dir", Class::Live),
    ("job_root_mode", Class::Live),
    // The answering ceilings are read when a turn starts, from the runtime
    // handle `/reload` swaps before the next line — the next turn observes
    // them, so they are live rather than pending.
    ("limits_session_requests", Class::Live),
    ("limits_session_tool_calls", Class::Live),
    ("limits_session_elapsed_seconds", Class::Live),
    ("limits_session_known_tokens", Class::Live),
    ("limits_ask_requests", Class::Live),
    ("limits_ask_tool_calls", Class::Live),
    ("limits_ask_elapsed_seconds", Class::Live),
    ("limits_ask_known_tokens", Class::Live),
    ("limits_job_budget_mode", Class::Live),
    ("limits_job_elapsed_seconds", Class::Live),
    ("limits_job_job_tokens", Class::Live),
    ("limits_job_known_tokens", Class::Live),
    ("limits_job_logical_requests", Class::Live),
    ("limits_job_transport_attempts", Class::Live),
    ("limits_job_tool_calls", Class::Live),
    ("limits_job_no_progress_turns", Class::Live),
    ("limits_job_repeat_limit", Class::Live),
    ("limits_job_wall_clock_seconds", Class::Live),
    ("limits_job_max_cost_usd", Class::Live),
    // The session's ceiling is seeded onto the session's own field at launch,
    // and `/reload` does not re-seed it — a reloaded value applies to the next
    // session, like the other launch-time fields.
    ("limits_session_cost_usd", Class::NextSession),
    ("compaction", Class::Live),
    ("compaction_trigger_percent", Class::Live),
    ("context_byte_budget", Class::Live),
    ("context_window_tokens", Class::Live),
    ("accepts_images", Class::Live),
    ("price_input_per_mtok", Class::Live),
    ("price_output_per_mtok", Class::Live),
    ("price_cached_input_per_mtok", Class::Live),
    ("endpoints", Class::Live),
    ("idle_timeout_seconds", Class::Live),
    ("limits_run_tokens_per_endpoint", Class::Live),
    ("limits_run_tool_calls", Class::Live),
    ("limits_run_turns", Class::Live),
    ("limits_run_no_progress_turns", Class::Live),
    ("limits_run_repeat_limit", Class::Live),
    ("limits_run_wall_clock_seconds", Class::Live),
    ("max_output_tokens", Class::Live),
    ("max_rows", Class::Live),
    ("memory_max_claims_per_contract", Class::Live),
    ("memory_max_contracts", Class::Live),
    ("memory_max_context_bytes", Class::Live),
    ("memory_choices", Class::Live),
    ("memory_mode", Class::Live),
    ("model", Class::Reseedable(ReseedTarget::Model)),
    ("output_color", Class::NextSession),
    // The bypass gate is read once, at launch, onto the session's own
    // `allow_bypass` field — the field the switch, the key cycle and the bar
    // read for the whole process. `/reload` swaps the runtime handle, not
    // that field, so a session that could not reach `bypass` still cannot
    // until it is started again.
    ("permissions_allow_bypass", Class::NextSession),
    // Read when an editor session opens, like the gate above.
    ("permissions_allow_bypass_in_editors", Class::NextSession),
    ("profile_dialect", Class::NextSession),
    ("profile_name", Class::Reseedable(ReseedTarget::Profile)),
    ("provider", Class::Reseedable(ReseedTarget::Provider)),
    ("query_timeout_seconds", Class::Live),
    ("read_only", Class::Live),
    // Read from `ResolvedAi` when the provider is built, which `/reload` does
    // again for the next turn — the same footing as `temperature`.
    ("reasoning_effort", Class::Live),
    ("request_timeout_seconds", Class::Live),
    ("retry_delays_ms", Class::Live),
    ("stall_timeout_seconds", Class::Live),
    ("show_thinking", Class::NextSession),
    ("temperature", Class::Live),
    // The `[tools] allow` list is read when a surface composes its toolset —
    // every turn for a session or an ask, every step for a run, every job for
    // coding — and `/reload` swaps the runtime handle before the next line, so
    // the next composition observes it. Live, like the coding settings.
    ("tools_allow", Class::Live),
    ("timeout_seconds", Class::Live),
    ("ui_theme", Class::NextSession),
];

/// Unlisted fields default to pending; this documents which that is today.
/// Test-only: its one consumer is the drift guard in `reload_tests.rs`, and
/// a documentation constant that no production path reads would otherwise be
/// dead code in a build without the gate.
#[cfg(test)]
pub(crate) const DEFAULTS_TO_PENDING: &[&str] = &["output_format"];

const OVERRIDE_NOTE: &str =
    "this session overrides it (use /provider, /model or /connect to change it here)";
const AUTHORITY_NOTE: &str = "data sharing is fixed for this session; use /privacy to change it here, or start a new session";
const UNRECOGNISED_NOTE: &str = "unrecognised setting; it takes effect in a new session";
pub(crate) const NEXT_SESSION_NOTE: &str = "takes effect in a new session";

pub(crate) fn classify_key(key: &str) -> Class {
    CLASS_TABLE
        .iter()
        .find(|(name, _)| *name == key)
        .map_or(Class::Unrecognised, |(_, class)| *class)
}

/// Route one changed diagnostics key into the plan.
pub(crate) fn classify_change(
    change: &ChangeLine,
    old: &RuntimeConfig,
    new: &RuntimeConfig,
    state: &SessionState,
    plan: &mut ReloadPlan,
) {
    match classify_key(&change.key) {
        Class::Live => plan.applied.push(change.clone()),
        Class::Authority => plan.pending.push(with_note(change, AUTHORITY_NOTE)),
        Class::NextSession => plan.pending.push(with_note(change, NEXT_SESSION_NOTE)),
        Class::Unrecognised => plan.pending.push(with_note(change, UNRECOGNISED_NOTE)),
        Class::Reseedable(target) => {
            if target.already_matches(new, state) {
                return;
            }
            // Untouched ⇔ the state's current value equals the old runtime's
            // value; then the new value is re-seeded. If the new value already
            // equals the state's current value, nothing is needed.
            if target.user_overrode(old, state) {
                plan.pending.push(with_note(change, OVERRIDE_NOTE));
            } else {
                plan.reseeded.push(change.clone());
                plan.reseed.write(target, new);
            }
        }
    }
}

fn with_note(change: &ChangeLine, note: &str) -> ChangeLine {
    let mut line = change.clone();
    line.note = Some(note.to_owned());
    line
}
