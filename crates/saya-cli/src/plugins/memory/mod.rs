//! The memory plugin: one tool, `remember`, that keeps a choice the person
//! stated in `MEMORY.md`.
//!
//! It exists only in an interactive chat with `[memory] choices` on, and is
//! advertised only once the person has typed something that sounds lasting.
//! It grants nothing: no permission, sandbox or SQL decision reads the file.

mod cues;
mod polarity;
mod tool;
mod typed;
mod wording;

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{RunContext, RunPlugin, RunSurface, ToolDefinition, ToolExecutor};
use saya_store::SqliteStateStore;

pub(crate) use tool::NAME;
pub(crate) use typed::TypedWords;

use crate::agent::tools::shell_policy::ModeCell;

/// What an interactive chat hands the run so it may remember: what the person
/// typed, the store the file sits beside, and the project's root when the
/// session has one.
#[derive(Clone)]
pub(crate) struct Remembering {
    pub(crate) typed: Arc<TypedWords>,
    pub(crate) state: SqliteStateStore,
    pub(crate) root: Option<PathBuf>,
}

/// The plugin, or `None` when this session does not remember.
pub(crate) fn plugin(
    remembering: Option<Remembering>,
    mode: ModeCell,
) -> Option<Arc<dyn RunPlugin>> {
    let Remembering { typed, state, root } = remembering?;
    Some(Arc::new(MemoryPlugin {
        typed: Arc::clone(&typed),
        executor: Arc::new(tool::RememberTool {
            typed,
            state,
            root,
            mode,
        }),
    }))
}

struct MemoryPlugin {
    typed: Arc<TypedWords>,
    executor: Arc<tool::RememberTool>,
}

#[async_trait]
impl RunPlugin for MemoryPlugin {
    fn name(&self) -> &'static str {
        "memory"
    }

    fn declared_tools(&self) -> &'static [&'static str] {
        &[tool::NAME]
    }

    fn activate(&self, ctx: &RunContext) -> bool {
        ctx.surface == RunSurface::Chat
    }

    fn definitions(&self, _ctx: &RunContext) -> Vec<ToolDefinition> {
        match self.typed.cued() {
            true => vec![tool::definition()],
            false => Vec::new(),
        }
    }

    fn executor(&self) -> Option<Arc<dyn ToolExecutor>> {
        Some(Arc::clone(&self.executor) as Arc<dyn ToolExecutor>)
    }
}

#[cfg(test)]
mod tests;
