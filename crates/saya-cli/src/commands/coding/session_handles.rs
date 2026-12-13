//! Handles a surface reads from the run's composed toolset: the MCP client the
//! root started.
//!
//! The toolset is composed inside the run and not reachable from outside it, so
//! its composition states these once and a surface (the editor protocol's
//! engine-state methods) reads them back.

use std::sync::{Arc, Mutex, PoisonError};

use crate::mcp::client::McpTools;

/// What the run's composition stated, and a surface may read.
#[derive(Default)]
pub(crate) struct SessionHandles {
    mcp: Mutex<Option<Arc<McpTools>>>,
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
}
