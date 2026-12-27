//! The factory's builder surface: the constructor and the `with_*` setters the
//! composition root uses to attach each lane to one helper.

use std::sync::Arc;

use saya_agent::ChatProvider;
use saya_config::{ResolvedAi, SecretResolver};
use saya_harness::coding::child::ChildFactoryError;

use super::CliChildFactory;
use super::TrustedCheckoutPair;
use crate::agent::provider;
use crate::agent::tools::shell_policy::ShellTool;
#[cfg(feature = "databases")]
use crate::commands::coding::database::CodingDatabaseTools;
use crate::data_hold::{DataHold, Guarded, Withheld};
use crate::data_replay::data_allowed;

impl CliChildFactory {
    /// Narrows this helper to the job's tool set. Called by the composition
    /// root, which holds the job: a helper never resolves a list of its own.
    pub(crate) fn with_tools(mut self, tools: saya_config::ResolvedTools) -> Self {
        self.tools = tools;
        self
    }

    /// Puts the job's hook engine in front of this helper's dispatch path.
    /// `None` — the job configured no hooks, or composed no engine — leaves
    /// the helper's executor exactly as it was.
    pub(crate) fn with_hooks(mut self, hooks: Option<Arc<crate::agent::hooks::Hooks>>) -> Self {
        self.hooks = hooks;
        self
    }

    #[cfg(feature = "databases")]
    pub(crate) fn with_databases(mut self, databases: CodingDatabaseTools) -> Self {
        self.databases = Some(Arc::new(databases));
        self
    }

    /// Keeps a helper model that may not receive query data away from a run
    /// that holds some: the run's `own` model answers for it then.
    pub(crate) fn with_data_guard(mut self, hold: Arc<DataHold>, own: ResolvedAi) -> Self {
        self.guard = Some((hold, own));
        self
    }

    pub(crate) fn with_payer(mut self, payer: crate::spending::Payer) -> Self {
        self.payer = Some(payer);
        self
    }

    /// The provider a helper on `ai` talks to.
    pub(super) fn provider(
        &self,
        ai: &ResolvedAi,
    ) -> Result<Box<dyn ChatProvider>, ChildFactoryError> {
        let build = |ai: &ResolvedAi| {
            let payer = self.payer.clone().ok_or_else(|| {
                ChildFactoryError::new(std::io::Error::other("nobody pays for this helper"))
            })?;
            provider::build(ai, self.resolver.as_ref(), payer).map_err(ChildFactoryError::new)
        };
        match &self.guard {
            Some((hold, own)) if !data_allowed(ai) && data_allowed(own) => Ok(Box::new(Guarded {
                preferred: Arc::from(build(ai)?),
                gate: Withheld::gate(hold, "helper", &ai.model),
                own: Arc::from(build(own)?),
                own_model: own.model.clone(),
            })),
            _ => build(ai),
        }
    }

    pub(crate) fn with_shell(mut self, shell: Option<Arc<ShellTool>>) -> Self {
        self.shell = shell;
        self
    }

    /// Joins this helper's workspace tools to the same read-witness store its
    /// shell records into.
    pub(in crate::agent::tools) fn with_read_witnesses(
        mut self,
        witnesses: Arc<crate::agent::tools::workspace::ReadWitnesses>,
    ) -> Self {
        self.read_witnesses = Some(witnesses);
        self
    }

    /// Attaches the job's own shell-output spool directory.
    pub(crate) fn with_spool_dir(mut self, dir: Option<std::path::PathBuf>) -> Self {
        self.spool_dir = dir;
        self
    }

    pub(crate) fn with_web(mut self, web: Option<Arc<crate::agent::tools::web::WebTools>>) -> Self {
        self.web = web;
        self
    }

    /// Puts the job's MCP lane beside this helper's other egressing tools.
    /// `None` — the job's mode reaches no server, or none is configured —
    /// leaves the helper's toolset exactly as it was.
    pub(crate) fn with_mcp(mut self, mcp: Option<Arc<crate::mcp::client::McpTools>>) -> Self {
        self.mcp = mcp;
        self
    }

    pub(crate) fn with_coding(
        mut self,
        operations: Arc<crate::commands::coding::checks::ChildCodingOperations>,
    ) -> Self {
        self.coding = Some(operations);
        self
    }

    /// Bounds every write this factory composes to the in-place job's
    /// approved `--write` scope. `None` leaves a managed checkout unbounded.
    pub(crate) fn with_write_scope(
        mut self,
        scope: Option<saya_harness::coding::integration::AssignedPaths>,
    ) -> Self {
        self.write_scope = scope;
        self
    }

    /// Puts the job's write ask behind every write this factory composes, so a
    /// helper's call is resolved by the job's mode exactly as the root's is.
    /// `None` — a detached composition — changes nothing.
    pub(crate) fn with_write_ask(
        mut self,
        ask: Option<Arc<crate::agent::tools::WriteAsk>>,
    ) -> Self {
        self.write_ask = ask;
        self
    }

    /// Assembles the factory from pieces prepared by `compose_child` in the
    /// same use-time verification flow.
    pub(crate) fn new(
        pair: TrustedCheckoutPair,
        ai: ResolvedAi,
        resolver: Arc<dyn SecretResolver>,
    ) -> Self {
        Self {
            pair,
            ai,
            resolver,
            shell: None,
            web: None,
            mcp: None,
            team: None,
            coding: None,
            #[cfg(feature = "databases")]
            databases: None,
            tools: saya_config::ResolvedTools::default(),
            hooks: None,
            guard: None,
            payer: None,
            write_scope: None,
            write_ask: None,
            read_witnesses: None,
            spool_dir: None,
        }
    }
}
