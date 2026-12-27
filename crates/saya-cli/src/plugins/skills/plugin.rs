//! The plugin that puts skills in front of a chat run.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{
    ContextBlock, PluginRegistry, RunContext, RunPlugin, RunSurface, ToolDefinition, ToolExecutor,
};

use super::Skills;
use super::listing::context_block;
use super::tool::{self, SkillTool};
use crate::commands::coding::RunPlugins;
use crate::documents::shelf::Shelf;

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

/// The registry a job's root run is supplied, or `None` when there are no
/// skills and no documents: a job with neither consults no registry at all, so
/// its requests are byte-for-byte what they were.
pub(crate) fn job_plugins(skills: &Arc<Skills>, documents: &Arc<Shelf>) -> Option<RunPlugins> {
    let attachments =
        (!documents.is_empty()).then(|| crate::plugins::attachment::plugin(Arc::clone(documents)));
    let plugins: Vec<_> = plugin(skills).into_iter().chain(attachments).collect();
    if plugins.is_empty() {
        return None;
    }
    let registry = PluginRegistry::new(plugins, &[]).ok()?;
    Some(RunPlugins {
        registry,
        context: RunContext {
            surface: RunSurface::Headless,
            database_profiles: 0,
        },
        primary: None,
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

    /// The interactive chat and a job's root run (`saya -p`, `saya start`,
    /// `saya run`). A helper a tool starts and a background run nobody watches
    /// say what they were asked and load nothing the user did not put in front
    /// of them.
    fn activate(&self, ctx: &RunContext) -> bool {
        matches!(ctx.surface, RunSurface::Chat | RunSurface::Headless)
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
