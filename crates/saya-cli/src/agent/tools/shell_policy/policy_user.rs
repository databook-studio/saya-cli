//! The lane a command the user typed takes: the policy's own decision with one
//! difference, who consented.

use saya_agent::ApprovalPolicy;
use serde_json::Value;

use super::{Lane, NEVER_REFUSAL, ShellPolicy};
use saya_config::CommandDecision;

impl ShellPolicy {
    /// The lane a command the user typed (`!git status`) takes.
    ///
    /// Typing the command is the user's consent for that one command, so the
    /// asking modes (`ask`, `accept-edits`) and `bypass` run it on the host
    /// without the question the model's own call would earn. Everything else is
    /// the model's decision unchanged, because none of it is about who is
    /// asking: a deny rule refuses first, in every mode and whoever typed the
    /// command; `read-only` serves the command from the write-denied sandbox
    /// (or refuses it where none is proven); `never` runs no shell.
    pub(crate) fn user_lane(&self, arguments: &Value) -> Lane {
        // Only the deny answer matters for a command the user typed, so the
        // repository is not read.
        let command = arguments.get("command").and_then(Value::as_str);
        if command.is_some_and(|command| {
            matches!(
                saya_config::decide(&self.rules, command, self.workspace.as_deref()),
                CommandDecision::Deny(_)
            )
        }) {
            return self.lane(arguments);
        }
        match self.mode.get() {
            ApprovalPolicy::Ask | ApprovalPolicy::AcceptEdits | ApprovalPolicy::Bypass => {
                Lane::Host(true)
            }
            ApprovalPolicy::ReadOnly => self.lane(arguments),
            ApprovalPolicy::Never => Lane::Refused(NEVER_REFUSAL.to_owned()),
        }
    }
}
