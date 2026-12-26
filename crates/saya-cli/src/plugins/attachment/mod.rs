//! The attachment plugin: it lets a run read further pages of a document
//! attached to its chat.
//!
//! It is part of every chat run, and of a one-shot run whose task names a
//! document. It offers its tool only while one is held: with none there is no
//! tool and no byte, and the request is what it was. It is composed after every
//! other plugin, so its one tool is the last name of the list and moves none
//! before it.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{RunContext, RunPlugin, RunSurface, ToolDefinition, ToolExecutor};

use crate::documents::shelf::Shelf;

mod tool;

pub(crate) use tool::NAME;

pub(crate) fn plugin(shelf: Arc<Shelf>) -> Arc<dyn RunPlugin> {
    let executor = Arc::new(tool::AttachmentTool::new(Arc::clone(&shelf)));
    Arc::new(AttachmentPlugin { shelf, executor })
}

struct AttachmentPlugin {
    shelf: Arc<Shelf>,
    executor: Arc<tool::AttachmentTool>,
}

#[async_trait]
impl RunPlugin for AttachmentPlugin {
    fn name(&self) -> &'static str {
        "attachment"
    }

    fn declared_tools(&self) -> &'static [&'static str] {
        &[NAME]
    }

    fn activate(&self, ctx: &RunContext) -> bool {
        matches!(ctx.surface, RunSurface::Chat | RunSurface::Headless)
    }

    /// Read before every request, so the tool comes with the first document.
    fn definitions(&self, _ctx: &RunContext) -> Vec<ToolDefinition> {
        if self.shelf.is_empty() {
            return Vec::new();
        }
        vec![tool::definition()]
    }

    fn executor(&self) -> Option<Arc<dyn ToolExecutor>> {
        Some(Arc::clone(&self.executor) as Arc<dyn ToolExecutor>)
    }
}

#[cfg(test)]
mod tests;
