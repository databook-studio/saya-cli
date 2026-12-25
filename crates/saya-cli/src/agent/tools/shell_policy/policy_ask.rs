//! What pre-answers a call, and when `ask` puts a sandboxed one to the
//! operator.
//!
//! A remembered answer is scoped by the lane it was given for. A host answer
//! (`shell:`) also covers the same command in the sandbox, which can do less;
//! a sandbox answer (`sandbox:`) covers only the sandbox.

use saya_agent::ApprovalPolicy;
use saya_config::CommandDecision;
use serde_json::Value;

use super::ShellPolicy;

impl ShellPolicy {
    /// Puts one call to the operator. No operator is a no: `lane` names an
    /// asking lane only where there is one.
    pub(super) async fn ask(&self, arguments: &Value) -> bool {
        let Some(prompt) = &self.prompt else {
            return false;
        };
        match self.why(arguments) {
            Some(why) => prompt.ask_because(arguments, why).await,
            None => prompt.ask(arguments).await,
        }
    }

    /// Why a call that usually runs unasked is being put to the operator. Read
    /// once a question is due, to be shown with it; it decides nothing.
    fn why(&self, arguments: &Value) -> Option<&'static str> {
        let command = arguments.get("command").and_then(Value::as_str)?;
        if self.git_write(arguments, self.decision(arguments)) {
            return Some("it writes into this repository's Git folder");
        }
        self.in_place(arguments, |place| {
            saya_config::why_asks(&self.rules, command, place)
        })
    }

    /// Whether a sandboxed call, whose root is writable under `ask`, needs a
    /// yes: somebody is there to give it, the command is not one of the vetted
    /// read-only ones, and nothing pre-answered it.
    pub(super) fn asks_for_sandbox(
        &self,
        arguments: &Value,
        decision: CommandDecision<'_>,
    ) -> bool {
        self.mode.get() == ApprovalPolicy::Ask
            && self.prompt.as_ref().is_some_and(|prompt| prompt.attended())
            && decision != CommandDecision::ReadOnly
            && !self.pre_answered(arguments, true, decision)
    }

    /// Whether a rule or a remembered answer covers this call. A write into the
    /// git directory is never pre-answered: the operator sees it.
    pub(super) fn pre_answered(
        &self,
        arguments: &Value,
        sandboxed: bool,
        decision: CommandDecision<'_>,
    ) -> bool {
        !self.git_write(arguments, decision)
            && (decision == CommandDecision::Allow || self.remembered(arguments, sandboxed))
    }

    /// Whether this job's remembered answers pre-answer this call without the
    /// operator: the call's own `shell:` token is one the store holds, or — for
    /// one release — the old `run_command` spelling's `command:<program>` token
    /// is, for a command that is that one program (see
    /// [`legacy_program_token`](crate::grant_token::legacy_program_token)). A
    /// sandboxed call also answers to its `sandbox:` token. A deny rule and the
    /// mode have each decided first. The store is the surface's own where it
    /// keeps one (a session binds it per turn) and the operator's otherwise. A
    /// command that is not one plain segment names no token, so it never
    /// matches.
    fn remembered(&self, arguments: &Value, sandboxed: bool) -> bool {
        let held = |token: Option<String>| token.is_some_and(|token| self.granted(&token));
        held(crate::grant_token::shell_token_for_host_route(arguments))
            || held(crate::grant_token::legacy_program_token(arguments))
            || (sandboxed && held(crate::grant_token::sandbox_token(arguments)))
    }

    /// Whether either store this shell consults remembers `token`.
    fn granted(&self, token: &str) -> bool {
        self.grants
            .as_ref()
            .is_some_and(|grants| grants.is_granted(token))
            || self
                .prompt
                .as_ref()
                .is_some_and(|prompt| prompt.granted(token))
    }
}
