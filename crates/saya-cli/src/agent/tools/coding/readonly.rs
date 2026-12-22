//! The root's read-only surface: a job with no working checkout (no approved
//! write path, or an in-place root) reads and searches its own folder but can
//! write nothing. The workspace tools are the shared read-only family, bound to
//! the job's root; the database and ask tools ride the coordinator exactly as
//! they do on a working checkout.
//!
//! A run with no workspace at all — the one-turn `ask` asked in a folder that
//! cannot root an in-place job — has no folder to read: its surface is the
//! coordinator's database tools and nothing else, so no file, search, shell or
//! write tool is advertised or served.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{
    ApprovalDecider, ImmutableAuthorityRefusal, ToolDefinition, ToolError, ToolExecutor,
};
use serde_json::Value;

use crate::agent::tools::DatabaseTools;
use crate::agent::tools::consent::Caller;
use crate::agent::tools::web::{WebTools, is_web_tool};
use crate::commands::coding::{CodingError, NativeCodingJob};

use super::parent::CodingTools;

pub(crate) struct ReadOnlyTools {
    coordinator: CodingTools,
    /// The workspace this run reads, when it has one: no workspace at all is a
    /// folder that cannot root a job, and it reads nothing.
    workspace: Option<DatabaseTools>,
    defs: Vec<ToolDefinition>,
    /// The web lane, present only for a job whose request limited its fetch to
    /// stated destinations: that statement is the approval, so a read-only job
    /// may read those pages and nothing else. Every other read-only job has
    /// none, as it always had.
    web: Option<Arc<WebTools>>,
    /// The plugin's database lane, when this run put the plugin on the chat
    /// surface: `None` — every job surface — decides database calls the way
    /// this surface always did.
    #[cfg(feature = "databases")]
    pub(super) db_lane: Option<Arc<crate::plugins::database::approval::DbApprovalLane>>,
}

impl ReadOnlyTools {
    /// Composes the read-only surface over the job's own folder. A write is
    /// never composed: the workspace definitions are the read family only, and
    /// the coordinator's database tools are the standard read-only pair.
    pub(crate) fn build(job: &Arc<NativeCodingJob>) -> Result<Self, CodingError> {
        let workspace = match job.has_workspace() {
            true => Some(DatabaseTools::for_child_checkout(
                job.read_only_workspace()?,
            )),
            false => None,
        };
        let coordinator = CodingTools {
            job: Arc::clone(job),
            databases: job.databases(),
            denials: super::owner_denial::DenialTally::default(),
        };
        let mut defs = Vec::new();
        if workspace.is_some() {
            crate::agent::tools::workspace::append_definitions(&mut defs, false);
        }
        if let Some(databases) = coordinator.databases.as_ref() {
            defs.extend(databases.definitions(None));
        }
        let web = job
            .web_egress()
            .filter(|egress| egress.fetch_scoped())
            .and_then(|egress| {
                WebTools::compose(
                    &egress,
                    job.approval_policy(),
                    job.operator(),
                    &Caller::Root {
                        job_id: job.job_id().clone(),
                    },
                    job.cancellation(),
                )
            })
            .map(Arc::new);
        if let Some(web) = &web {
            defs.extend(web.definitions());
        }
        // The same evidence rule every coding surface applies: `list` is
        // covered by the search tools unless the request or `[tools] allow`
        // asks for it; stated fetch destinations are the request for the web.
        let evidence = crate::agent::tools::advertisement::Evidence::new(
            job.task().to_owned(),
            web.as_ref().is_some_and(|web| web.web_stated()),
        );
        defs.retain(|definition| {
            crate::agent::tools::advertisement::advertised(&evidence, job.tools(), &definition.name)
        });
        crate::agent::tools::narrow(&mut defs, job.tools());
        Ok(Self {
            coordinator,
            workspace,
            defs,
            web,
            #[cfg(feature = "databases")]
            db_lane: None,
        })
    }

    pub(crate) fn definitions(&self) -> Vec<ToolDefinition> {
        self.defs.clone()
    }

    fn advertises(&self, name: &str) -> bool {
        self.defs.iter().any(|definition| definition.name == name)
    }
}

/// The canonical name a call resolves to: `bash` is the model's spelling of
/// `shell`, which this surface never serves.
fn canonical(name: &str) -> &str {
    crate::agent::tools::workspace::canonical_name(name)
}

#[async_trait]
impl ToolExecutor for ReadOnlyTools {
    fn advertised_definitions(&self) -> Option<Vec<ToolDefinition>> {
        None
    }

    async fn settle_invocation(&self) -> Result<(), ToolError> {
        match &self.workspace {
            Some(workspace) => workspace.settle_invocation().await,
            None => Ok(()),
        }
    }

    async fn execute_with_context(
        &self,
        name: &str,
        arguments: Value,
        context: saya_agent::ToolExecutionContext,
    ) -> Result<Value, ToolError> {
        let name = canonical(name);
        if !self.advertises(name) {
            return Err(ToolError::UnsupportedTool);
        }
        if let Some(web) = self.web.as_ref().filter(|_| is_web_tool(name)) {
            return web.call(name, &arguments).await;
        }
        if crate::commands::coding::database::routes_here(name) {
            return self
                .coordinator
                .execute_with_context(name, arguments, context)
                .await;
        }
        // Only a workspace tool reaches here, and only the defs above are
        // advertised: a run with no workspace has none of them.
        self.workspace
            .as_ref()
            .ok_or(ToolError::UnsupportedTool)?
            .execute_with_context(name, arguments, context)
            .await
    }

    async fn execute(&self, name: &str, arguments: Value) -> Result<Value, ToolError> {
        let name = canonical(name);
        if !self.advertises(name) {
            return Err(ToolError::UnsupportedTool);
        }
        if let Some(web) = self.web.as_ref().filter(|_| is_web_tool(name)) {
            return web.call(name, &arguments).await;
        }
        if crate::commands::coding::database::routes_here(name) {
            return self.coordinator.execute(name, arguments).await;
        }
        self.workspace
            .as_ref()
            .ok_or(ToolError::UnsupportedTool)?
            .execute(name, arguments)
            .await
    }
}

#[async_trait]
impl ApprovalDecider for ReadOnlyTools {
    async fn approve(&self, tool: &ToolDefinition, arguments: &Value) -> bool {
        if let Some(web) = self.web.as_ref().filter(|_| is_web_tool(&tool.name)) {
            return self.advertises(&tool.name) && web.approve(tool, arguments).await;
        }
        if self.advertises(&tool.name) {
            return true;
        }
        // A write-shaped call is the same closed class every checkout-less
        // toolset refuses, with the same wording and repeat guard.
        self.coordinator.approve(tool, arguments).await
    }

    fn refusal_detail(&self, tool: &ToolDefinition, arguments: &Value) -> Option<String> {
        if let Some(web) = self.web.as_ref().filter(|_| is_web_tool(&tool.name)) {
            return web.refusal_detail(tool, arguments);
        }
        self.coordinator.refusal_detail(tool, arguments)
    }

    fn immutable_authority_refusal(
        &self,
        tool: &ToolDefinition,
        arguments: &Value,
    ) -> Option<ImmutableAuthorityRefusal> {
        self.coordinator
            .immutable_authority_refusal(tool, arguments)
    }
}
