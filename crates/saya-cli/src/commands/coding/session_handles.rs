//! Handles a surface reads from the run's composed toolset: the MCP client the
//! root started and the registry holding the root shell's background runs.
//!
//! The toolset is composed inside the run and not reachable from outside it, so
//! its composition states these once and a surface (the editor protocol's
//! engine-state methods) reads them back. The registry is held weakly: a
//! surface looking at a run's processes must never keep them alive past the
//! run, which ends them when its tools go.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use saya_agent::CancellationToken;
use saya_harness::runner::BackgroundRuns;

use super::HelperObserver;
use crate::mcp::client::McpTools;

/// What the run's composition stated, and a surface may read.
#[derive(Default)]
pub(crate) struct SessionHandles {
    mcp: Mutex<Option<Arc<McpTools>>>,
    gone: Mutex<CancellationToken>,
    runs: Mutex<Option<Weak<BackgroundRuns>>>,
    observer: Mutex<Option<Arc<dyn HelperObserver>>>,
    choices: super::helper_choices::HelperChoices,
    team: Arc<super::team::TeamHub>,
}

impl SessionHandles {
    /// States the MCP client the root composed, or that there is none.
    pub(crate) fn note_mcp(&self, mcp: Option<&Arc<McpTools>>) {
        *self.mcp.lock().unwrap_or_else(PoisonError::into_inner) = mcp.cloned();
    }

    /// The root's MCP client, when it composed one.
    pub(crate) fn mcp(&self) -> Option<Arc<McpTools>> {
        self.mcp
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// What fires when whoever the surface talks to has gone.
    pub(crate) fn note_gone(&self, gone: CancellationToken) {
        *self.gone.lock().unwrap_or_else(PoisonError::into_inner) = gone;
    }

    pub(crate) fn gone(&self) -> CancellationToken {
        self.gone
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Stops the root's MCP servers: the run has ended, whoever still reads them.
    pub(crate) fn end_mcp(&self) {
        if let Some(mcp) = self.mcp() {
            mcp.stop();
        }
    }

    /// Installs the surface's view of the helpers this run starts.
    pub(crate) fn set_observer(&self, observer: Arc<dyn HelperObserver>) {
        *self.observer.lock().unwrap_or_else(PoisonError::into_inner) = Some(observer);
    }

    /// The surface's view of helpers, when it installed one.
    pub(crate) fn observer(&self) -> Option<Arc<dyn HelperObserver>> {
        self.observer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// What the lead chose for each helper, and the skills offered to them.
    pub(super) fn choices(&self) -> &super::helper_choices::HelperChoices {
        &self.choices
    }

    /// The session's team: its background workers and what they said.
    pub(crate) fn team(&self) -> &Arc<super::team::TeamHub> {
        &self.team
    }

    /// States the registry of the root shell's background runs.
    pub(crate) fn note_runs(&self, runs: &Arc<BackgroundRuns>) {
        *self.runs.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::downgrade(runs));
    }

    /// The root shell's background runs, while the shell lives.
    pub(crate) fn runs(&self) -> Option<Arc<BackgroundRuns>> {
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(Weak::upgrade)
    }
}
