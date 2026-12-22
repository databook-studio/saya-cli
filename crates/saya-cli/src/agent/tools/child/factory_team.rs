//! A background worker's place in the team, composed beside its tools.

use saya_agent::ToolDefinition;

use super::{ChildTools, CliChildFactory};
use crate::commands::coding::team::TeamLink;

impl CliChildFactory {
    /// States that this helper is a worker of the team: it is given the team's
    /// tools. `None` — every foreground helper — changes nothing.
    pub(crate) fn with_team(mut self, link: Option<TeamLink>) -> Self {
        self.team = link;
        self
    }

    /// A background worker's team tools, appended after everything else.
    pub(super) fn attach_team_tools(
        &self,
        tools: &mut ChildTools,
        definitions: &mut Vec<ToolDefinition>,
    ) {
        if let Some(link) = &self.team {
            definitions.extend(tools.attach_team(link.clone()));
        }
    }
}
