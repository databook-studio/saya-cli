//! The reminder plugin: it lets a run set, list and cancel reminders in the
//! host's application.
//!
//! It activates only on a chat surface whose front handed it a host, which the
//! ACP front does only for a client that advertised reminders. A front with none
//! registers nothing: no tool, no byte, the request as it was. It is composed
//! after every other plugin, so its one tool is the last name of the list.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{RunContext, RunPlugin, RunSurface, ToolDefinition, ToolExecutor};

use crate::chat::ReminderHost;

mod answer;
mod arguments;
mod tool;

pub(crate) fn plugin(host: Option<Arc<dyn ReminderHost>>) -> Option<Arc<dyn RunPlugin>> {
    host.map(|host| {
        let executor = Arc::new(tool::ReminderTool::new(host));
        Arc::new(ReminderPlugin { executor }) as Arc<dyn RunPlugin>
    })
}

struct ReminderPlugin {
    executor: Arc<tool::ReminderTool>,
}

#[async_trait]
impl RunPlugin for ReminderPlugin {
    fn name(&self) -> &'static str {
        "reminder"
    }

    fn declared_tools(&self) -> &'static [&'static str] {
        &[tool::NAME]
    }

    /// Every chat run of a front with a host; helpers are composed elsewhere and
    /// register no reminder plugin.
    fn activate(&self, ctx: &RunContext) -> bool {
        ctx.surface == RunSurface::Chat
    }

    fn definitions(&self, _ctx: &RunContext) -> Vec<ToolDefinition> {
        vec![tool::definition()]
    }

    fn executor(&self) -> Option<Arc<dyn ToolExecutor>> {
        Some(Arc::clone(&self.executor) as Arc<dyn ToolExecutor>)
    }
}

#[cfg(test)]
mod tests;
