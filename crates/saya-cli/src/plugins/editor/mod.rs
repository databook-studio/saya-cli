//! The editor plugin: one tool, `insert_into_editor`, that asks the host's
//! editor to insert text (typically SQL) at the cursor or in a new cell.
//!
//! It exists only on a surface whose front has an editor
//! ([`ChatFront::editor`](crate::chat::ChatFront::editor)); without one the run
//! registers nothing and its requests are byte-for-byte what they were. The
//! tool runs nothing and writes no workspace file, so it never reaches the SQL
//! path and asks no approval: the host decides, and its answer, including a
//! refusal, goes back to the model in plain words.

mod tool;

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{RunContext, RunPlugin, RunSurface, ToolDefinition, ToolExecutor};

use crate::chat::EditorHost;
use crate::chat::editor::Target;

pub(crate) use tool::{APPLIED_NOTE, DECLINED_NOTE, MAX_TEXT_BYTES, NAME};

/// The targets the tool offers, in wire spelling.
pub(crate) const TARGETS: [&str; 2] = Target::NAMES;

/// The plugin for `host`, or `None` when the surface has no editor.
pub(crate) fn plugin(host: Option<Arc<dyn EditorHost>>) -> Option<Arc<dyn RunPlugin>> {
    let host = host?;
    Some(Arc::new(EditorPlugin {
        executor: Arc::new(tool::InsertTool::new(host)),
    }))
}

struct EditorPlugin {
    executor: Arc<tool::InsertTool>,
}

#[async_trait]
impl RunPlugin for EditorPlugin {
    fn name(&self) -> &'static str {
        "editor"
    }

    fn declared_tools(&self) -> &'static [&'static str] {
        &[tool::NAME]
    }

    /// Only the interactive chat has a host editor to ask.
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

#[cfg(all(test, feature = "databases"))]
pub(crate) use tool::definition as tool_definition;

#[cfg(test)]
mod tests;
