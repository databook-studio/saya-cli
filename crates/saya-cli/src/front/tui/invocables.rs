//! The names the surface runs as a message beside the built-in commands: the
//! user's own commands and the session's skills.

use crate::plugins::skills::Skills;
use crate::slash::catalog;
use crate::slash::user_commands::UserCommands;

/// One skill as the palette lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SkillRow {
    pub(crate) name: String,
    pub(crate) usage: String,
    pub(crate) summary: String,
}

/// The names a `/name words` line may run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Invocables {
    pub(crate) commands: Vec<String>,
    pub(crate) skills: Vec<SkillRow>,
}

impl Invocables {
    /// What `commands` and `skills` offer. A skill a built-in or an own command
    /// shadows is not listed.
    pub(crate) fn of(commands: &UserCommands, skills: &Skills) -> Self {
        let commands: Vec<String> = commands.claimed().map(str::to_owned).collect();
        let skills = skills
            .iter()
            .filter(|skill| !catalog::is_command(&skill.name) && !commands.contains(&skill.name))
            .map(|skill| SkillRow::new(&skill.name, &skill.description))
            .collect();
        Self { commands, skills }
    }

    /// Whether `line` runs one of these.
    pub(crate) fn names_line(&self, line: &str) -> bool {
        let Some(rest) = line.strip_prefix('/') else {
            return false;
        };
        let name = rest.split(char::is_whitespace).next().unwrap_or_default();
        self.commands.iter().any(|command| command == name)
            || self.skills.iter().any(|skill| skill.name == name)
    }
}

impl SkillRow {
    pub(crate) fn new(name: &str, description: &str) -> Self {
        Self {
            name: name.to_owned(),
            usage: format!("/{name} [words]"),
            summary: description.split_whitespace().collect::<Vec<_>>().join(" "),
        }
    }
}
