//! The review that follows a build turn on its own (`[ai.review] auto =
//! "after_changes"`): one more read-only turn over what the build turn changed,
//! run by the one port every chat front drives, so no front decides it alone.
//!
//! It never follows a review, never follows a turn that changed nothing (plan
//! mode changes nothing), and never reaches a one-shot `-p` run, which has no
//! session to follow a turn with. The review text lands in the chat as any
//! answer does; the build model does not act on it unless the user asks.

use saya_agent::ToolMetadata;
use saya_config::ReviewAuto;

/// The tools whose completed call changed the working tree.
const WORKSPACE_CHANGE: [&str; 5] = [
    "write",
    "edit",
    "notebook_edit",
    "create_document",
    "delete",
];

/// Whether any call of the turn completed a change to the working tree.
pub(crate) fn changed_files(tools: &[ToolMetadata]) -> bool {
    tools
        .iter()
        .any(|tool| tool.status == "completed" && WORKSPACE_CHANGE.contains(&tool.name.as_str()))
}

/// The prompt of the review that follows this turn, or `None` when none does.
/// `review_running` is whether the turn just ended was itself a review;
/// `prompt` is the review prompt for this workspace, or why there is none.
pub(crate) fn decide(
    auto: ReviewAuto,
    tools: &[ToolMetadata],
    review_running: bool,
    prompt: Result<String, String>,
) -> Option<String> {
    if auto != ReviewAuto::AfterChanges || review_running || !changed_files(tools) {
        return None;
    }
    prompt.ok()
}

#[cfg(test)]
#[path = "auto_review_tests.rs"]
mod tests;
