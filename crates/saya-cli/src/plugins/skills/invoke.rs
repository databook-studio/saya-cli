//! `/name words` typed by the user: the named skill's text, loaded for that
//! turn. It is the `skill` tool's own result, so its labels, bounds and private
//! file rules are the tool's, and as data it grants nothing.

use super::tool::SkillTool;
use super::{Skill, Skills};
use crate::slash::catalog;

impl Skills {
    /// The skill a `/name words` line names. A built-in command keeps its name;
    /// an own command is resolved before a line reaches this.
    pub(crate) fn named(&self, line: &str) -> Option<&Skill> {
        let rest = line.trim_start().strip_prefix('/')?;
        let name = rest.split(char::is_whitespace).next()?;
        (!catalog::is_command(name))
            .then(|| self.get(name))
            .flatten()
    }

    /// What a turn carries after such a line: the skill, or why it cannot be read.
    pub(crate) fn turn_block(&self, line: &str) -> Option<Result<String, String>> {
        let skill = self.named(line)?;
        Some(match SkillTool::instructions(skill) {
            Ok(result) => Ok(format!(
                "The user ran the skill `{}` with this line. Follow its instructions, shown \
                 as the `skill` tool returns them:\n{result}",
                skill.name
            )),
            Err(error) => Err(format!("/{}: {error}", skill.name)),
        })
    }
}
