//! Native parent tools adapt the same job owner used by terminal controls.
mod direct;
/// What the working-checkout root advertises of its composed toolset: the one
/// predicate the advertisement and the dispatch gate read, and the evidence it
/// is filtered by (`direct_tools.rs` is the composition itself).
mod direct_advertise;
/// The advertisement's mode gate: which of the root's tools the run's mode
/// reaches, read from the old session's own family rules.
mod direct_mode;
mod direct_tools;
mod owner_denial;
mod parent;
pub(crate) mod plan_gate;
mod readonly;
mod root_approval;
#[cfg(feature = "databases")]
mod root_db_lane;
mod root_mcp;
mod root_mcp_late;
mod root_mcp_search;
pub(crate) use root_mcp::build_for_helper;
pub(crate) mod root_change;
mod root_check;
mod root_progress;
mod root_rewind;
mod root_shell;
mod root_user_shell;
mod root_web;
mod routes;
/// The host lane's secret stripping, shared with every other surface that
/// composes a `shell` (a run's per-step toolsets strip the same names).
pub(crate) mod shell_secrets;
pub(crate) mod task_tool;
mod team_defs;
mod team_tools;
pub(crate) use direct::RootTools;
pub(crate) use parent::definitions;
#[cfg(all(test, feature = "databases"))]
pub(crate) use root_rewind::RootRewind;
pub(crate) use team_tools::TeamTools;

#[cfg(test)]
#[path = "direct_allow_tests.rs"]
mod direct_allow_tests;

#[cfg(test)]
#[path = "root_mcp_late_tests.rs"]
mod root_mcp_late_tests;

#[cfg(test)]
#[path = "direct_mcp_search_tests.rs"]
mod direct_mcp_search_tests;

#[cfg(feature = "databases")]
#[cfg(test)]
#[path = "direct_ask_tests.rs"]
mod direct_ask_tests;

#[cfg(test)]
#[path = "default_advertisement_tests.rs"]
mod default_advertisement_tests;

#[cfg(feature = "databases")]
#[cfg(test)]
#[path = "direct_db_lane_tests.rs"]
mod direct_db_lane_tests;

#[cfg(feature = "databases")]
#[cfg(test)]
#[path = "direct_db_job_tests.rs"]
mod direct_db_job_tests;

#[cfg(test)]
#[path = "direct_tests.rs"]
mod direct_tests;

#[cfg(test)]
#[path = "direct_web_tests.rs"]
mod direct_web_tests;

#[cfg(test)]
#[path = "direct_write_ask_tests.rs"]
mod direct_write_ask_tests;

#[cfg(test)]
#[path = "background_advertisement_tests.rs"]
mod background_advertisement_tests;

#[cfg(test)]
mod helper_offers_tests;

#[cfg(test)]
#[path = "evidence_append_tests.rs"]
mod evidence_append_tests;

#[cfg(test)]
#[path = "helpers_concurrency_tests.rs"]
mod helpers_concurrency_tests;

#[cfg(test)]
#[path = "readonly_tests.rs"]
mod readonly_tests;

#[cfg(test)]
#[path = "root_rewind_advertisement_tests.rs"]
mod root_rewind_advertisement_tests;

#[cfg(test)]
#[path = "root_shell_advertisement_tests.rs"]
mod root_shell_advertisement_tests;

#[cfg(test)]
#[path = "root_shell_background_tests.rs"]
mod root_shell_background_tests;

#[cfg(test)]
#[path = "root_shell_tests.rs"]
mod root_shell_tests;

#[cfg(test)]
#[path = "root_shell_output_bound_tests.rs"]
mod root_shell_output_bound_tests;

#[cfg(test)]
#[path = "root_shell_exit_tests.rs"]
mod root_shell_exit_tests;

#[cfg(test)]
#[path = "root_shell_silent_read_tests.rs"]
mod root_shell_silent_read_tests;

#[cfg(test)]
#[path = "root_shell_mode_tests.rs"]
mod root_shell_mode_tests;

#[cfg(test)]
#[path = "plan_gate_tests.rs"]
mod plan_gate_tests;

// The twins read `plan_gate_tests` and the root-compose fixture, both gated
// `any(target_os = "macos", target_os = "linux")`, so they carry their gate.
#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
#[path = "plan_gate_twin_tests.rs"]
mod plan_gate_twin_tests;

#[cfg(test)]
mod document_tool_tests;
#[cfg(test)]
#[path = "notebook_advertisement_tests.rs"]
mod notebook_advertisement_tests;

#[cfg(test)]
#[path = "tool_order_tests.rs"]
mod tool_order_tests;

#[cfg(test)]
#[path = "tests_lean_advertisement.rs"]
mod tests_lean_advertisement;

#[cfg(test)]
#[path = "team_tools_fixture.rs"]
mod team_tools_fixture;

#[cfg(test)]
#[path = "team_tools_calls_tests.rs"]
mod team_tools_calls_tests;

#[cfg(test)]
#[path = "team_tools_tests.rs"]
mod team_tools_tests;
use saya_agent::{LocalStateEffect, ToolConcurrency, ToolDefinition, ToolEffect};
use serde_json::Value;

/// Child delegation stays unused unless the operator asked for a helper.
pub(crate) const OPTIONAL_DELEGATION: &str = "Optional. Use this only when the user asked you to \
hand work to a helper; otherwise do the work directly. ";

/// The spec-fidelity rule every delegation description carries: the operator's
/// request outranks anything the coordinator adds to an assignment. The root
/// prompt states the same rule in the same words; one constant keeps the three
/// surfaces from drifting apart.
pub(crate) const REQUEST_AUTHORITY_RULE: &str = "The user's request is the only authority for \
requirements: do not invent requirements, formats or conventions where it leaves room, prefer \
the most conventional reading, and mark any interpretation you add as 'my reading' with the \
request sentence it interprets.";

/// The shared shape of the coding tools: the write flag decides approval and
/// local state. They are `Concurrent`, so the agent runner may overlap several
/// calls from one turn — `helpers` is what that buys, several helpers at once.
pub(crate) fn definition(
    name: &str,
    description: &str,
    parameters: Value,
    write: bool,
) -> ToolDefinition {
    ToolDefinition {
        name: name.into(),
        description: description.into(),
        read_only: !write,
        parameters,
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: write,
            local_state: if write {
                LocalStateEffect::WriteWorkspace
            } else {
                LocalStateEffect::Read
            },
        },
        concurrency: ToolConcurrency::Concurrent,
        completion: None,
    }
}
