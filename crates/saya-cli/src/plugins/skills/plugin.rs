//! The plugin that puts skills in front of a chat run.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{ContextBlock, RunContext, RunPlugin, RunSurface, ToolDefinition, ToolExecutor};

use super::Skills;
use super::listing::context_block;
use super::tool::{self, SkillTool};

/// The plugin for `skills`, or `None` when there are none: a session with no
/// skill registers nothing, so its requests carry no byte of this feature.
pub(crate) fn plugin(skills: &Arc<Skills>) -> Option<Arc<dyn RunPlugin>> {
    (!skills.is_empty()).then(|| {
        Arc::new(SkillsPlugin {
            skills: Arc::clone(skills),
            executor: Arc::new(SkillTool::new(Arc::clone(skills))),
        }) as Arc<dyn RunPlugin>
    })
}

struct SkillsPlugin {
    skills: Arc<Skills>,
    executor: Arc<SkillTool>,
}

#[async_trait]
impl RunPlugin for SkillsPlugin {
    fn name(&self) -> &'static str {
        "skills"
    }

    fn declared_tools(&self) -> &'static [&'static str] {
        &[tool::NAME]
    }

    /// The interactive chat only: a job, a helper and a one-shot run say what
    /// they were asked and load nothing the user did not put in front of them.
    fn activate(&self, ctx: &RunContext) -> bool {
        ctx.surface == RunSurface::Chat
    }

    fn definitions(&self, _ctx: &RunContext) -> Vec<ToolDefinition> {
        vec![tool::definition()]
    }

    fn executor(&self) -> Option<Arc<dyn ToolExecutor>> {
        Some(Arc::clone(&self.executor) as Arc<dyn ToolExecutor>)
    }

    /// The listing rides the turn's user message as untrusted data, not the
    /// system prompt: a project skill's description is repository text, and the
    /// system prompt is the one place such text must never be.
    async fn context(&self, _ctx: &RunContext, _prompt: &str) -> Vec<ContextBlock> {
        context_block(&self.skills).into_iter().collect()
    }
}
