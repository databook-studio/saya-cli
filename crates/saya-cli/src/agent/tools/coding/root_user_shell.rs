//! The root's shell, reached by a command the user typed (`!git status`).

use saya_agent::ToolError;
use serde_json::Value;

use super::direct::RootTools;

impl RootTools {
    /// Runs one command the user typed in the run's own shell, under the policy
    /// every model call of it meets. A surface with no working folder has no
    /// shell to put it in.
    pub(crate) async fn user_shell(&self, command: &str) -> Result<Value, ToolError> {
        match self {
            RootTools::ReadOnly(_) => {
                Err(ToolError::Runner(crate::chat::bang::NO_SHELL.to_owned()))
            }
            RootTools::WorkingCheckout(direct) => match &direct.shell {
                Some(shell) => shell.user_call(command).await,
                None => Err(ToolError::Runner(crate::chat::bang::NO_SHELL.to_owned())),
            },
        }
    }
}
