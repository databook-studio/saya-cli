//! The ask-user plugin: one tool, `ask_user`, that puts a question to the
//! person in the host's own dialog and returns their words.
//!
//! It exists only on a surface whose front can ask
//! ([`ChatFront::asker`](crate::chat::ChatFront::asker)); without one the run
//! registers nothing and its requests are byte-for-byte what they were. The
//! tool runs nothing and writes nothing, so it never reaches the SQL path and
//! asks no approval: it is a question, and its answer is text.

mod tool;

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{RunContext, RunPlugin, RunSurface, ToolDefinition, ToolExecutor};

use crate::chat::AskHost;

/// The plugin for `host`, or `None` when the surface has nobody to ask.
pub(crate) fn plugin(host: Option<Arc<dyn AskHost>>) -> Option<Arc<dyn RunPlugin>> {
    let host = host?;
    Some(Arc::new(AskUserPlugin {
        executor: Arc::new(tool::AskTool::new(host)),
    }))
}

struct AskUserPlugin {
    executor: Arc<tool::AskTool>,
}

#[async_trait]
impl RunPlugin for AskUserPlugin {
    fn name(&self) -> &'static str {
        "ask_user"
    }

    fn declared_tools(&self) -> &'static [&'static str] {
        &[tool::NAME]
    }

    /// Only the interactive chat has a person to ask.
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
