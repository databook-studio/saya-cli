//! The configured check as one more command on this shell's host lane.
//!
//! The check is decided exactly as the same command line typed to `shell`
//! would be: a deny rule refuses it in every mode, `read-only` and `never`
//! refuse it, `ask` puts it to the operator (and refuses where nobody can
//! answer), `bypass` runs it. A refused check never spawns. This module only
//! asks the one [`ShellPolicy`] and then runs through the harness runner on
//! the one [`WorkspaceShell`]; it grants nothing of its own.

use saya_agent::CheckRun;
use saya_harness::coding::check::{CheckSpec, run_check};
use serde_json::json;

use super::policy::Lane;
use super::tool::ShellTool;

impl ShellTool {
    /// Runs the check if the shell's policy admits its command line, and
    /// reports it. `None` when refused, not answered, or not runnable.
    pub(crate) async fn run_check(&self, spec: &CheckSpec) -> Option<CheckRun> {
        let arguments = json!({ "command": spec.command_line(), "sandbox": false });
        // The check runs on the host, so only a host decision admits it: the
        // sandbox being allowed for a command says nothing about this.
        if !matches!(self.policy.lane(&arguments), Lane::Host(_))
            || !self.policy.approve(&arguments).await
        {
            return None;
        }
        let report = run_check(&self.shell, spec).await.ok()?;
        Some(CheckRun {
            program: spec.program().to_owned(),
            exit_code: report.exit_code,
            timed_out: report.timed_out,
            cancelled: report.cancelled,
            elapsed: report.elapsed,
            output: report.output,
        })
    }
}
