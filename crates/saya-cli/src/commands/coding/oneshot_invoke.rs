//! A `-p` task that is a `/name words` line: an own command is expanded and a
//! skill is loaded, as a session does both. Any other task is sent as written.

use super::job_skills::Offered;
use crate::slash::user_commands::{UserCommands, UserLine};

/// The message the run's turn carries for `task`, or why its name is refused.
pub(super) fn turn_text(
    task: &str,
    offered: &Offered,
    config_home: &std::path::Path,
) -> Result<String, String> {
    if !task.trim_start().starts_with('/') {
        return Ok(task.to_owned());
    }
    let project = offered
        .workspace
        .as_deref()
        .map(|root| root.join(".saya").join("commands"));
    let commands: UserCommands =
        crate::slash::user_commands::load_with(config_home, project.as_deref(), &offered.packages);
    match commands.route(task) {
        UserLine::Prompt(prompt) => Ok(prompt),
        UserLine::Refused(reason) => Err(reason),
        UserLine::Builtin => match offered.skills.turn_block(task) {
            Some(block) => Ok(format!("{task}\n\n{}", block?)),
            None => Ok(task.to_owned()),
        },
    }
}
