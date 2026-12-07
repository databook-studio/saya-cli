//! A command the user typed (`!git status`), run in this job's own shell.

use saya_agent::ToolError;
use serde_json::Value;

use super::NativeCodingJob;

impl NativeCodingJob {
    /// Runs one command the user typed through the run's own `shell` — the same
    /// tool, lane decision and deny rules a model call meets — with the typing
    /// as the consent a model call would have asked for. The reason is the
    /// policy's or the runner's own sentence, for the surface to show.
    ///
    /// A run that is not open has no shell yet, and says so.
    pub(crate) async fn run_user_shell(&self, command: &str) -> Result<Value, String> {
        let Some(session) = self.root_run.session() else {
            return Err("the session's run is not open".to_owned());
        };
        session
            .tools
            .user_shell(command)
            .await
            .map_err(|error| match error {
                ToolError::Runner(reason) => reason,
                other => other.to_string(),
            })
    }
}
