//! One `shell` run, in the lane already decided: started in the background,
//! or waited for and answered.

use std::time::Duration;

use saya_agent::{CancellationToken, ToolError};
use saya_harness::runner::ShellCall;
use saya_types::WorkspacePath;
use serde_json::{Value, json};

use super::arguments::validate;
use super::policy::Lane;
use super::tool::ShellTool;

impl ShellTool {
    /// The one run, in the lane a caller decided.
    pub(super) async fn run_in(
        &self,
        arguments: &Value,
        lane: Lane,
        stop: Option<CancellationToken>,
    ) -> Result<Value, ToolError> {
        validate(arguments, self.background)?;
        let command = arguments
            .get("command")
            .and_then(Value::as_str)
            .ok_or(ToolError::UnsupportedProperty)?;
        let (sandboxed, lane_notice) = match lane {
            Lane::Sandbox(notice) => (true, notice),
            // Reached only once `approve` got the operator's yes.
            Lane::AskSandbox => (true, None),
            Lane::Host(_) => (false, None),
            // `approve` refuses this call before `execute` is reached; one
            // that arrives here anyway is refused with the same reason.
            Lane::Refused(reason) => return Err(ToolError::Runner(reason.to_owned())),
        };
        let mut call = ShellCall::new(command).with_sandbox(sandboxed);
        call.stop = stop;
        if sandboxed && let Some(spawn) = self.confinement().await? {
            call = call.with_confinement(spawn);
        }
        if let Some(workdir) = arguments
            .get("workdir")
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty())
        {
            let path = WorkspacePath::try_from(workdir.to_owned())
                .map_err(|_| ToolError::PathNotString)?;
            call = call.with_workdir(path);
        }
        if let Some(millis) = arguments.get("timeout").and_then(Value::as_u64) {
            call = call.with_timeout(Duration::from_millis(millis));
        }
        if arguments.get("run_in_background") == Some(&Value::Bool(true)) {
            let id = self
                .shell
                .start_background(call.with_background(true))
                .await
                .map_err(|error| ToolError::Runner(error.to_string()))?;
            let mut started = json!({
                "id": id,
                "status": "running",
                "stdout": "",
                "stderr": "",
                "sandboxed": sandboxed,
            });
            // The lane a start took is the lane a foreground call would take,
            // notice and all: a detached command rerouted to the sandbox says
            // so where the model already reads where its command ran.
            if let Some(notice) = lane_notice {
                started["lane_notice"] = Value::String(notice.to_owned());
            }
            return Ok(started);
        }
        let outcome = self
            .shell
            .run(call)
            .await
            .map_err(|error| ToolError::Runner(error.to_string()))?;
        if outcome.cancelled {
            return Err(ToolError::Runner(
                "the root workspace shell was cancelled".into(),
            ));
        }
        // A foreground call that outlived its timeout is still running: the
        // model reads its id here and reaches it with `shell_output`, exactly
        // as a run it started detached.
        if let Some(id) = outcome.moved_to_background {
            let after = outcome.moved_after.unwrap_or_default().as_secs().max(1);
            let bounded = self.bound(&outcome.stdout, &outcome.stderr);
            let mut result = json!({
                "id": id,
                "status": "running",
                "timed_out": true,
                "notice": format!(
                    "moved to background after {after} s; read it with `shell_output`"
                ),
                "stdout": bounded.stdout,
                "stderr": bounded.stderr,
                "truncated": bounded.truncated,
                "sandboxed": outcome.sandboxed,
            });
            crate::agent::tools::omit_default_flag(&mut result, "truncated", false);
            if let Some(notice) = lane_notice {
                result["lane_notice"] = Value::String(notice.to_owned());
            }
            return Ok(result);
        }
        // A successful single-file view is a read witness: the file's digest
        // right now guards a later edit that carries no digest. Anything
        // compound, redirected, piped or option-shaped records nothing.
        if outcome.exit_code == Some(0)
            && let Some(target) = &self.read_witness
        {
            super::view::record(target, command);
        }
        // The shape is the model's, so the flags it reads at their default are
        // left out: a cancelled run returned above, so `cancelled` is always
        // false here and is not carried at all, and `truncated`/`timed_out`
        // are served only when they are true. `sandboxed` stays either way:
        // it says which lane the command took, not a default.
        let bounded = self.bound(&outcome.stdout, &outcome.stderr);
        let mut result = json!({
            "exit_code": outcome.exit_code,
            "stdout": bounded.stdout,
            "stderr": bounded.stderr,
            "truncated": outcome.truncated || bounded.truncated,
            "timed_out": outcome.timed_out,
            "sandboxed": outcome.sandboxed,
        });
        for flag in ["truncated", "timed_out"] {
            crate::agent::tools::omit_default_flag(&mut result, flag, false);
        }
        // Where the lane was rerouted to the sandbox because no operator could
        // answer, the reason rides with the result: the model reads where its
        // command ran, and why, from the one place it is already reading.
        if let Some(notice) = lane_notice {
            result["lane_notice"] = Value::String(notice.to_owned());
        }
        Ok(result)
    }
}
