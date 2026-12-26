//! The tools of MCP servers that were ready only after the run was composed.
//!
//! A turn's tool list never changes for them while it runs. At the start of the
//! next turn they are appended behind what was sent before, so a request's
//! prefix stays what it was; a run no server joins late sends the same bytes as
//! ever. Past `[tools] mcp_search_threshold` the late ones are found by
//! `mcp_search`, and what is already in the list stays there.

use std::sync::{Arc, PoisonError};

use saya_agent::ToolDefinition;

use super::direct::RootTools;
use super::direct_tools::DirectCodingTools;
use crate::mcp::client::McpTools;
use crate::mcp::client::search::McpSearch;

fn is_family(definition: &&ToolDefinition) -> bool {
    McpTools::owns(&definition.name)
}

impl RootTools {
    /// Adds the tools of servers that became ready since the last turn.
    pub(crate) fn join_late_mcp(&self) {
        if let RootTools::WorkingCheckout(direct) = self {
            direct.join_late_mcp();
        }
    }
}

impl DirectCodingTools {
    pub(super) fn join_late_mcp(&self) {
        let Some(mcp) = &self.mcp else {
            return;
        };
        let mut joined = mcp.join();
        crate::agent::tools::narrow(&mut joined, &self.tools);
        if joined.is_empty() {
            return;
        }
        let mut late = self.late_mcp.lock().unwrap_or_else(PoisonError::into_inner);
        let before = self.defs.iter().chain(late.iter()).filter(is_family);
        let family = before.count() + joined.len();
        let pairs = (joined.iter())
            .map(|definition| (definition.name.clone(), definition.description.clone()));
        if let Some(search) = self.mcp_search.get() {
            search.add(pairs);
        } else if family > mcp.search_threshold() {
            let search = McpSearch::new(pairs).gated_by(Arc::clone(mcp));
            let _ = self.mcp_search.set(search);
        }
        late.extend(joined);
    }

    /// The late tools, in the order they joined.
    pub(super) fn late_mcp(&self) -> Vec<ToolDefinition> {
        self.late_mcp
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
