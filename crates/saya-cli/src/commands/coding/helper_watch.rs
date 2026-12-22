//! A background helper's start and end, stated to the surface's observer: the
//! same two facts a foreground helper states from `task_run`, so a host that
//! shows helpers as sessions of their own shows these too.

use saya_types::AgentId;

use super::background::Finished;
use super::{HelperEnd, HelperExtras, NativeCodingJob};

impl NativeCodingJob {
    /// Helper `agent` of `kind` was admitted in the background with
    /// `assignment` (the description, a blank line, the prompt).
    pub(super) fn observe_started(
        &self,
        kind: &str,
        assignment: &str,
        agent: &AgentId,
        extras: &HelperExtras,
    ) {
        let Some(observer) = self.handles.observer() else {
            return;
        };
        let (description, prompt) = assignment.split_once("\n\n").unwrap_or((assignment, ""));
        let facts = self.helper_facts(kind, extras, true);
        observer.started(agent.as_str(), description, prompt, &facts);
    }

    /// Background helper `agent` ended: stopped, finished or failed, with what
    /// it reported. Nothing is stated for a helper the registry no longer holds.
    pub(super) fn observe_ended(&self, agent: &AgentId, finished: Option<&Finished>, report: &str) {
        self.team_ended(agent, finished, report);
        let (Some(observer), Some(finished)) = (self.handles.observer(), finished) else {
            return;
        };
        let end = if finished.stopped {
            HelperEnd::Cancelled
        } else if finished.done {
            HelperEnd::Done
        } else {
            HelperEnd::Failed
        };
        observer.finished(agent.as_str(), end, report);
    }
}
