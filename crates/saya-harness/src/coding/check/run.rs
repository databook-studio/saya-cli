//! Running the configured check: one argv, one host-lane shell call.
//!
//! The check is the user's own command (`[job.check]`, user layer only), run
//! as a call on the same [`WorkspaceShell`] every other host command uses, so
//! the environment scrub (`HostPolicy::remove_env`), the secret-value scrub,
//! the `redact()` pass, the workdir containment, the wall-clock timeout and
//! the process-group kill are that path's own: nothing here spawns. Whether
//! the command may run at all (mode, deny rules, approval) is the caller's
//! decision, taken on the same policy as any host command before this runs.
//!
//! The argv is rendered to one `sh -c` line with every non-trivial argument
//! single-quoted, so each element reaches the program as exactly one argument
//! and nothing is interpreted. Where that cannot be proven (Windows `cmd.exe`
//! has no sound quoting), an argument outside a small safe alphabet is refused.

use std::time::{Duration, Instant};

use crate::runner::{RunnerError, ShellCall, WorkspaceShell};

const MAX_ARGS: usize = 64;
const MAX_ARG_BYTES: usize = 8192;
const MAX_ARGV_BYTES: usize = 32 * 1024;
const MAX_TIMEOUT: Duration = Duration::from_secs(300);
const MIN_OUTPUT_BYTES: usize = 256;
const MAX_OUTPUT_BYTES: usize = 32 * 1024;
/// The widest an elision marker can be, reserved inside the output cap.
const MARKER_RESERVE: usize = 48;

/// Why a spec or a run was refused before anything spawned.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    #[error("check refused: {0}")]
    Refused(&'static str),
    #[error(transparent)]
    Runner(#[from] RunnerError),
}

/// A validated check command and its bounds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckSpec {
    program: String,
    args: Vec<String>,
    timeout: Duration,
    max_output_bytes: usize,
}

impl CheckSpec {
    /// Validates the shape again, whatever the config already did: the
    /// program is a bare, plain name, the arguments are bounded and NUL-free,
    /// and the timeout and output cap sit inside their ceilings.
    pub fn new(
        program: &str,
        args: Vec<String>,
        timeout: Duration,
        max_output_bytes: usize,
    ) -> Result<Self, CheckError> {
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte);
        if program.is_empty()
            || program.len() > 128
            || program.starts_with('-')
            || !saya_types::is_bare_name(program)
            || !program.bytes().all(plain)
        {
            return Err(CheckError::Refused("the program must be a bare name"));
        }
        if args.len() > MAX_ARGS
            || args
                .iter()
                .any(|a| a.len() > MAX_ARG_BYTES || a.contains('\0'))
            || args.iter().map(String::len).sum::<usize>() > MAX_ARGV_BYTES
        {
            return Err(CheckError::Refused("the arguments exceed their bounds"));
        }
        if timeout.is_zero() || timeout > MAX_TIMEOUT {
            return Err(CheckError::Refused("the timeout is outside 1ms..=300s"));
        }
        if !(MIN_OUTPUT_BYTES..=MAX_OUTPUT_BYTES).contains(&max_output_bytes) {
            return Err(CheckError::Refused("the output cap is outside 256..=32768"));
        }
        Ok(Self {
            program: program.to_owned(),
            args,
            timeout,
            max_output_bytes,
        })
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    /// The one shell line the check runs as. A caller that puts the command
    /// to the shell policy decides on exactly this text.
    pub fn command_line(&self) -> String {
        let mut line = self.program.clone();
        for arg in &self.args {
            line.push(' ');
            line.push_str(&quote(arg));
        }
        line
    }

    fn quotable(&self) -> bool {
        !cfg!(windows) || self.args.iter().all(|arg| is_safe(arg))
    }
}

fn is_safe(arg: &str) -> bool {
    !arg.is_empty()
        && arg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-./:=,+@".contains(&b))
}

fn quote(arg: &str) -> String {
    if is_safe(arg) {
        arg.to_owned()
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

/// What one check run reported. `output` is redacted and at most the spec's
/// cap, tail first: the end of a build log is where its errors are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckReport {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub elapsed: Duration,
    pub output: String,
    pub elided_bytes: u64,
}

impl CheckReport {
    pub fn passed(&self) -> bool {
        self.exit_code == Some(0) && !self.timed_out && !self.cancelled
    }
}

/// Runs the check on the shell's host lane in the workspace root. The shell
/// must allow the host lane and must kill, not detach, on timeout; both are
/// refused otherwise, before anything spawns.
pub async fn run_check(
    shell: &WorkspaceShell,
    spec: &CheckSpec,
) -> Result<CheckReport, CheckError> {
    if !spec.quotable() {
        return Err(CheckError::Refused(
            "an argument cannot be quoted safely here",
        ));
    }
    if shell.detaches_on_timeout() {
        return Err(CheckError::Refused(
            "the shell would detach the check on timeout",
        ));
    }
    let started = Instant::now();
    let call = ShellCall::new(spec.command_line())
        .with_timeout(spec.timeout)
        .with_sandbox(false);
    let outcome = shell.run(call).await?;
    let mut combined = outcome.stdout.text;
    if !outcome.stderr.text.is_empty() {
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(&outcome.stderr.text);
    }
    let dropped = outcome.stdout.dropped_bytes + outcome.stderr.dropped_bytes;
    let (output, trimmed) = keep_tail(combined, spec.max_output_bytes);
    Ok(CheckReport {
        exit_code: outcome.exit_code,
        timed_out: outcome.timed_out,
        cancelled: outcome.cancelled,
        elapsed: started.elapsed(),
        output,
        elided_bytes: dropped + trimmed,
    })
}

/// Keeps the last bytes that fit `cap` with a marker, on a char boundary.
fn keep_tail(text: String, cap: usize) -> (String, u64) {
    if text.len() <= cap {
        return (text, 0);
    }
    let mut start = text.len() - (cap - MARKER_RESERVE);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let marker = format!("[... {start} bytes elided]\n");
    (format!("{marker}{}", &text[start..]), start as u64)
}
