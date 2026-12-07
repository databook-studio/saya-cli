//! `!command`: a command the user runs themselves, shown in the transcript and
//! noted for the model's next request.
//!
//! One operation, two adapters. The full-screen surface and the line front both
//! read a line with [`parse`], check the session's mode with [`admit`], run the
//! command through the run's own `shell` policy
//! ([`NativeCodingJob::run_user_shell`](crate::commands::coding::NativeCodingJob)),
//! and keep what it printed as a [`Ran`]. A [`Ran`] is the command block both
//! surfaces draw ([`Ran::block_text`] for the line front, the same step a model
//! `shell` call draws for the full-screen one) and the note the next request
//! carries ([`Notes`], in `bang_note.rs`).
//!
//! Bounds. The command runs under the shell's own limits: a 120 s default
//! timeout (a longer command is moved to the background, not killed), the
//! shell's capture cap per stream, and the sandbox or host lane the permission
//! mode names.
//! What is *shown* and *noted* is [`saya_agent::step_output`]'s text: redacted
//! with the shared redactor, then at most 40 lines and 4096 bytes, head and
//! tail around a cut marker. A note is capped again by [`Notes`].
//!
//! `saya -p` and `--turn-file` never reach this module: there `!` is plain text
//! for the model.

use saya_agent::PermissionMode;
use serde_json::{Value, json};

/// What `!` alone says.
pub(crate) const HINT: &str = "`!` runs a command you type, such as `!git status`; type `\\!` to \
     send a message that starts with `!`";

/// What `!command` says in Plan mode: the words of the `/run` refusal, and the
/// same way out.
pub(crate) const PLAN_REFUSAL: &str = "this session is in Plan mode, so `!` runs no command — \
     switch to Build with `/mode build` if it is intended";

/// What `!command` says where the run has no shell to put it in.
pub(crate) const NO_SHELL: &str = "this session has no shell: it has no working folder";

/// One composer line, read for `!`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Bang {
    /// `!git status`: the command, without the `!`.
    Run(String),
    /// `!` alone: say the hint.
    Hint,
    /// `\!text`: the line is a message that starts with `!`; this is it, the
    /// backslash removed.
    Literal(String),
}

/// Reads one line: `!command` after optional spaces is a command, `\!text` is
/// the escape, and anything else is not this module's.
pub(crate) fn parse(line: &str) -> Option<Bang> {
    let line = line.trim_start();
    if line.starts_with("\\!") {
        return Some(Bang::Literal(line[1..].trim_end().to_owned()));
    }
    let command = line.strip_prefix('!')?.trim();
    Some(if command.is_empty() {
        Bang::Hint
    } else {
        Bang::Run(command.to_owned())
    })
}

/// Whether a session in `mode` may run the user's command: Plan mode runs
/// nothing; every other mode leaves the decision to the shell's own policy.
pub(crate) fn admit(mode: PermissionMode) -> Result<(), &'static str> {
    if mode == PermissionMode::Plan {
        Err(PLAN_REFUSAL)
    } else {
        Ok(())
    }
}

/// How a command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum End {
    /// It exited with this code.
    Exited(i64),
    /// It was killed, or ended without a code.
    NoCode,
    /// It outlived the timeout.
    TimedOut,
    /// It outlived the timeout and was moved to the background, in the shell's
    /// own words.
    Detached(String),
    /// The policy or the runner refused it, and nothing ran.
    Refused(String),
}

/// One command the user ran: what was typed, how it ended, and what it printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ran {
    /// The command, redacted: it is shown and noted, never executed from here.
    pub(crate) command: String,
    pub(crate) end: End,
    /// What it printed, redacted and bounded.
    pub(crate) output: Option<String>,
}

impl Ran {
    /// A command that did not run, for this reason.
    pub(crate) fn refused(command: &str, reason: impl Into<String>) -> Self {
        Self {
            command: saya_types::redact(command),
            end: End::Refused(reason.into()),
            output: None,
        }
    }

    /// The command as the shell tool's result states how it ended.
    pub(crate) fn from_result(command: &str, result: &Value) -> Self {
        let end = if let Some(notice) = result.get("notice").and_then(Value::as_str) {
            End::Detached(notice.to_owned())
        } else if result.get("timed_out") == Some(&Value::Bool(true)) {
            End::TimedOut
        } else {
            match result.get("exit_code").and_then(Value::as_i64) {
                Some(code) => End::Exited(code),
                None => End::NoCode,
            }
        };
        Self {
            command: saya_types::redact(command),
            end,
            output: saya_agent::step_output(result),
        }
    }

    /// Whether the command ran at all: a refusal leaves nothing to note.
    pub(crate) fn ran(&self) -> bool {
        !matches!(self.end, End::Refused(_))
    }

    /// Whether the command ran and did not succeed.
    pub(crate) fn failed(&self) -> bool {
        match &self.end {
            End::Exited(code) => *code != 0,
            End::NoCode | End::TimedOut => true,
            End::Detached(_) | End::Refused(_) => false,
        }
    }

    /// The one line a step carries for how it ended; a failure says `failed`,
    /// which is how a step reads as one.
    pub(crate) fn summary(&self) -> String {
        match &self.end {
            End::Exited(0) => "exit 0".to_owned(),
            End::Exited(code) => format!("failed: exit {code}"),
            End::NoCode => "failed: no exit code".to_owned(),
            End::TimedOut => "failed: timed out".to_owned(),
            End::Detached(notice) => notice.clone(),
            End::Refused(reason) => reason.clone(),
        }
    }

    /// The step arguments a model `shell` call would carry.
    pub(crate) fn arguments(&self) -> Value {
        json!({ "command": self.command })
    }

    /// The command block as plain text, for the line front: the command, what it
    /// printed, and how it ended.
    pub(crate) fn block_text(&self) -> String {
        let mut text = format!("$ {}", self.command);
        if let End::Refused(reason) = &self.end {
            text.push_str(&format!("\n{reason}"));
            return text;
        }
        if let Some(output) = &self.output {
            text.push('\n');
            text.push_str(output);
        }
        text.push_str(&format!("\n[{}]", self.summary()));
        text
    }
}

#[cfg(test)]
#[path = "bang_tests.rs"]
mod tests;
