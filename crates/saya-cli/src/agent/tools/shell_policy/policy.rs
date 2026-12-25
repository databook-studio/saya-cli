//! The lane decision: where a call runs, why it was refused, and the one
//! resolution `approve` and `execute` both read.

use std::path::{Path, PathBuf};

use saya_agent::{ApprovalPolicy, SessionGrants};
use saya_config::{CommandDecision, CommandRules, ShellPlace};
use serde_json::Value;

use super::ModeCell;
use crate::agent::tools::consent::Prompt;

#[path = "policy_ask.rs"]
mod ask;
#[path = "policy_user.rs"]
mod user;

/// The refusal a host call earns under `ask` when no operator is present to
/// answer it and no sandbox is proven to fall back to. The way to the host from
/// a driver that cannot be asked is named, so the refusal is actionable rather
/// than merely true — and named for the surfaces that have it: `saya run`
/// refuses `bypass` outright, so it is not promised a lane it cannot take.
pub(crate) const HOST_APPROVAL_UNAVAILABLE: &str = "running on the host needs the user's approval \
     and no operator is available here: reach it with --approval-mode bypass, or allow this \
     command with --allow-command <prefix>";

/// What a host call under `ask` is told when no operator could answer it and
/// the proven sandbox took the call instead. The reroute is stated in the
/// result, so a command that fails for want of network is attributable to the
/// lane it ran in rather than read as a host failure.
pub(crate) const SANDBOX_DOWNGRADE_NOTICE: &str = "no operator could approve a host call, so it \
     ran in the sandbox: no network, writes confined to the checkout. Reach the host with \
     --approval-mode bypass or --allow-command <prefix>";

/// The refusal a host call earns under `read-only` when no sandbox is proven,
/// where the shell would exist only inside one.
pub(crate) const READ_ONLY_REFUSAL: &str = "this session is read-only: the shell runs only inside the sandbox, where nothing in the \
     checkout is writable";

/// The refusal a sandboxed call earns where the mode's sandbox cannot be proven
/// and the mode is one that writes.
pub(crate) const SANDBOX_UNPROVEN: &str = "the shell's sandbox could not be prepared on this host";

/// The refusal a call earns under `never`. A surface advertises no shell in
/// that mode at all — [`compose`](super::compose::compose) returns `None` — so a built shell never
/// reaches this; it is here so the lane decision stays total.
pub(crate) const NEVER_REFUSAL: &str = "this session runs no shell";

/// The lane one call takes: the sandbox, the host, or a refusal. Resolved
/// once by [`ShellPolicy::lane`] and read by both `approve` and `execute`, so
/// the two can never disagree about where a call runs or why it was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Lane {
    /// The proven sandbox, unasked: writes confined to the checkout. The
    /// notice is present only where a host call was rerouted here because no
    /// operator could answer it — the reason the model is owed, so a failure
    /// for want of network is attributable to this lane. A call that asked for
    /// the sandbox, and a mode that serves it by its own rule (`read-only`),
    /// carry `None`: nothing was taken from them.
    Sandbox(Option<&'static str>),
    /// The proven sandbox with a writable root, once the operator says yes:
    /// what `ask` does with a sandboxed command that nothing pre-answered.
    AskSandbox,
    /// The host, with whether something other than the operator pre-answered
    /// the call: a permission rule, or a `shell:` grant this job remembered
    /// from an earlier "yes for this run". Either way the call reaches the
    /// host under `ask` without reaching the operator; every other host call
    /// reaches the mode's own decision.
    Host(bool),
    /// Refuse, for this reason.
    Refused(String),
}

/// The lane decision and the operator that answers the host lane: the part of
/// a shell that does not depend on which workspace it runs in, shared by every
/// surface that advertises `shell`.
pub(crate) struct ShellPolicy {
    /// The mode every call resolves — the job's shared cell where the composing
    /// surface handed one, and this policy's own otherwise.
    mode: ModeCell,
    /// The operator's approver for the host lane, when one is present. Its
    /// operator also holds the job's remembered grants, which pre-answer a call
    /// the mode would otherwise ask about.
    prompt: Option<Prompt>,
    /// Whether the shell this policy decides for holds a sandbox lane.
    has_sandbox: bool,
    /// The trusted command-prefix rules. A deny rule refuses in every mode;
    /// an allow rule pre-answers the host lane under `ask`.
    rules: CommandRules,
    /// The surface's own "yes for this run" store, where it keeps one
    /// independently of an operator — a session binds it per turn. Read by
    /// [`remembered`](Self::remembered) beside the prompt's store.
    grants: Option<SessionGrants>,
    /// The workspace root, when one is known, bounding the leading `cd` the
    /// rule matcher may strip.
    workspace: Option<PathBuf>,
}

impl ShellPolicy {
    pub(crate) fn new(
        policy: ApprovalPolicy,
        prompt: Option<Prompt>,
        has_sandbox: bool,
        rules: CommandRules,
        workspace: Option<PathBuf>,
    ) -> Self {
        Self {
            mode: ModeCell::new(policy),
            prompt,
            has_sandbox,
            rules,
            grants: None,
            workspace,
        }
    }

    /// Binds the surface's own store: the grants it consults beside whatever
    /// the operator remembers. The session shell the deleted body composed was
    /// its production caller; the grant tests bind a store here directly.
    #[cfg(test)]
    pub(crate) fn with_grants(mut self, grants: Option<SessionGrants>) -> Self {
        self.grants = grants;
        self
    }

    /// Follows a caller's shared mode cell: every call resolves the mode the
    /// cell holds, not the one this policy was composed under.
    pub(crate) fn following(mut self, mode: ModeCell) -> Self {
        self.mode = mode;
        self
    }

    /// The mode in force now.
    pub(super) fn mode(&self) -> ApprovalPolicy {
        self.mode.get()
    }

    /// Why nothing runs when `mode`'s sandbox cannot be proven.
    pub(super) fn unproven(&self, mode: ApprovalPolicy) -> &'static str {
        match mode {
            ApprovalPolicy::ReadOnly => READ_ONLY_REFUSAL,
            ApprovalPolicy::Never => NEVER_REFUSAL,
            _ => SANDBOX_UNPROVEN,
        }
    }

    /// Whether this call asks for the host lane: `sandbox` is omitted or
    /// false, or this host has no sandbox lane to give it.
    pub(crate) fn wants_host(&self, arguments: &Value) -> bool {
        arguments.get("sandbox") != Some(&Value::Bool(true)) || !self.has_sandbox
    }

    /// The command-prefix decision for this call, if the call names one.
    ///
    /// The vetted read-only set skips the operator's question, so it is read
    /// over the place the command would run: the call's own `workdir`, the
    /// shared private-path screen ([`saya_harness::workspace::private_path`],
    /// which a configuration crate cannot see), and, for `git`, what `git`
    /// itself would take from the repository there. Nothing is kept between
    /// calls.
    fn decision<'a>(&'a self, arguments: &Value) -> CommandDecision<'a> {
        let Some(command) = arguments.get("command").and_then(Value::as_str) else {
            return CommandDecision::Unmatched;
        };
        self.in_place(arguments, |place| {
            saya_config::decide_at(&self.rules, command, place)
        })
    }

    /// Reads the place this call would run in and hands it to `read`.
    pub(super) fn in_place<T>(
        &self,
        arguments: &Value,
        read: impl FnOnce(&ShellPlace<'_>) -> T,
    ) -> T {
        let search_path = std::env::var_os("PATH");
        let git = |dir: &Path, root: &Path| {
            let Some(git) = saya_harness::coding::git::usable_git() else {
                return false;
            };
            let env: Vec<_> = std::env::vars_os().collect();
            saya_harness::coding::git::runs_no_repository_program(git, dir, root, &env)
        };
        let place = ShellPlace {
            root: self.workspace.as_deref(),
            workdir: arguments.get("workdir").and_then(Value::as_str),
            search_path: search_path.as_deref(),
            cdpath: std::env::var_os("CDPATH").is_some(),
            private: &saya_harness::workspace::private_path,
            git: &git,
        };
        read(&place)
    }

    /// Whether this command changes the checkout's git directory, as an
    /// argument or a redirect target, without being one of the vetted
    /// read-only commands. A read-only command cannot change the git
    /// directory, so the set keeps its question-skipping answer; every other
    /// command that names one is put to the operator however the rules and the
    /// run's remembered answers read. The same reading the write tools use
    /// decides the names, so a `.git` pointer file's gitdir is covered here
    /// too.
    fn git_write(&self, arguments: &Value, decision: CommandDecision<'_>) -> bool {
        if decision == CommandDecision::ReadOnly {
            return false;
        }
        let Some(command) = arguments.get("command").and_then(Value::as_str) else {
            return false;
        };
        saya_config::named_paths(command)
            .iter()
            .any(|path| super::super::git_write::targets_git_dir(self.workspace.as_deref(), path))
    }

    /// The lane this call takes, decided once. The mode is read from the
    /// policy's cell on every call, so a mode stated between two calls decides
    /// the second. A deny rule refuses in every mode, `bypass` included. An
    /// allow rule that covers every segment of a substitution-free command
    /// pre-answers the host lane under the asking modes; it never widens
    /// `read-only` or `never`. A command that changes the checkout's git
    /// directory is never pre-answered — neither by a rule nor by a remembered
    /// answer — so the operator sees it in the asking modes. A command the
    /// vetted read-only set answers
    /// ([`CommandDecision::ReadOnly`]) skips the same question — but only where
    /// an operator is there to answer it: the set skips a question, and with
    /// nobody to ask the lane falls back exactly as before. A `shell:` grant
    /// the job's operator remembered
    /// pre-answers the same way, and only here — after the rule and after the
    /// mode, for a call the mode would otherwise put to the operator. Every
    /// other call is decided as before: a call that named the sandbox on a host
    /// that holds one runs there — put to the operator first under `ask` (see
    /// [`asks_for_sandbox`](Self::asks_for_sandbox)) — and the two asking modes (`ask`,
    /// `accept-edits`) run a host call when an operator is there to answer and
    /// otherwise fall back to the sandbox when
    /// one is proven, carrying the reason no operator could be asked, and
    /// refusing when none is; `read-only` serves it from the sandbox with the
    /// root write-denied, refusing when no sandbox is proven; and `never` has
    /// no shell to run it in.
    pub(crate) fn lane(&self, arguments: &Value) -> Lane {
        let decision = self.decision(arguments);
        if let CommandDecision::Deny(rule) = decision {
            return Lane::Refused(format!(
                "the command is denied by the permission rule `{}`",
                rule.text()
            ));
        }
        if !self.wants_host(arguments) && self.mode.get() != ApprovalPolicy::Never {
            return if self.asks_for_sandbox(arguments, decision) {
                Lane::AskSandbox
            } else {
                Lane::Sandbox(None)
            };
        }
        let rule_allowed = decision == CommandDecision::Allow;
        match self.mode.get() {
            ApprovalPolicy::Bypass => Lane::Host(rule_allowed),
            ApprovalPolicy::Ask | ApprovalPolicy::AcceptEdits => {
                let pre_answered = self.pre_answered(arguments, false, decision);
                // The vetted read-only set skips a question, not the consent
                // path: with no operator to skip, today's fallback stands.
                let read_only = self.prompt.is_some() && decision == CommandDecision::ReadOnly;
                if pre_answered || self.prompt.is_some() {
                    Lane::Host(pre_answered || read_only)
                } else if self.has_sandbox {
                    Lane::Sandbox(Some(SANDBOX_DOWNGRADE_NOTICE))
                } else {
                    Lane::Refused(HOST_APPROVAL_UNAVAILABLE.to_owned())
                }
            }
            ApprovalPolicy::ReadOnly if self.has_sandbox => Lane::Sandbox(None),
            ApprovalPolicy::ReadOnly => Lane::Refused(READ_ONLY_REFUSAL.to_owned()),
            ApprovalPolicy::Never => Lane::Refused(NEVER_REFUSAL.to_owned()),
        }
    }

    /// Decides one call. The lane [`lane`](Self::lane) names is allowed
    /// outright — a sandboxed call that needs no question, a
    /// pre-answered host call because the operator stated the prefix or the job
    /// remembered the answer, and a host call under `bypass` because the mode
    /// said so — and only the host lane under an asking mode reaches the
    /// operator, which is told who is asking.
    pub(crate) async fn approve(&self, arguments: &Value) -> bool {
        match self.lane(arguments) {
            Lane::Sandbox(_) => true,
            Lane::AskSandbox => self.ask(arguments).await,
            Lane::Host(pre_answered) => {
                if pre_answered {
                    return true;
                }
                // `lane` names the host under an asking mode only when an
                // operator is there to answer, so those are the modes that
                // ask. Any other mode naming the host (`bypass`) allowed it
                // outright.
                if !matches!(
                    self.mode.get(),
                    ApprovalPolicy::Ask | ApprovalPolicy::AcceptEdits
                ) {
                    return true;
                }
                // This runs on the host, whatever the call named: the
                // operator is not told it is sandboxed.
                let mut call = arguments.clone();
                if let Some(map) = call.as_object_mut() {
                    map.remove("sandbox");
                }
                self.ask(&call).await
            }
            Lane::Refused(_) => false,
        }
    }

    /// Whether [`approve`](Self::approve) would put this call to the operator:
    /// an unallowed host call under an asking mode, or an unallowed writable
    /// sandbox call under `ask`, with an operator present. Every other call is
    /// automatic.
    pub(crate) fn would_ask(&self, arguments: &Value) -> bool {
        match self.lane(arguments) {
            Lane::AskSandbox => true,
            Lane::Host(pre_answered) => {
                !pre_answered
                    && matches!(
                        self.mode.get(),
                        ApprovalPolicy::Ask | ApprovalPolicy::AcceptEdits
                    )
                    && self.prompt.is_some()
            }
            Lane::Sandbox(_) | Lane::Refused(_) => false,
        }
    }

    /// The typed refusal this call earns, or `None` where it does not.
    pub(crate) fn refusal_detail(&self, arguments: &Value) -> Option<String> {
        match self.lane(arguments) {
            Lane::Refused(reason) => Some(reason),
            Lane::Sandbox(_) | Lane::AskSandbox | Lane::Host(_) => None,
        }
    }
}
