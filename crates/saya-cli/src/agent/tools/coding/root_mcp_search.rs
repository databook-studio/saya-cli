//! The root's MCP search: past `[tools] mcp_search_threshold` the family is
//! found by `mcp_search` instead of advertised whole.
//!
//! The decision is made once, at composition, over the family that survived
//! `[tools] allow` — the tools the model could actually have been offered — so
//! a setup at or below the threshold composes no search at all and advertises
//! exactly the bytes it did before this existed. Past it, the advertisement is
//! every non-MCP tool as before, then `mcp_search` at the END, then the tools
//! the model has loaded in load order: a load only ever appends, so the
//! request prefix a provider caches moves once per load and never reorders.
//!
//! A helper child keeps the full advertisement: its list is fixed when it is
//! composed and nothing re-reads it, so a tool loaded mid-run could never be
//! called there.

use std::sync::Arc;

use saya_agent::{ToolDefinition, ToolError};

use super::direct_tools::DirectCodingTools;
use crate::mcp::client::McpTools;
use crate::mcp::client::search::{McpSearch, SEARCH_TOOL};

impl DirectCodingTools {
    /// Switches the MCP family to search when it is larger than the lane's
    /// threshold. Called once after the composition and the job's `[tools]
    /// allow` list have been applied to `defs`; a lane-less root, or a family
    /// within the threshold, is left exactly as composed.
    pub(crate) fn attach_mcp_search(&mut self) {
        let Some(mcp) = &self.mcp else {
            return;
        };
        let family: Vec<(String, String)> = self
            .defs
            .iter()
            .filter(|definition| McpTools::owns(&definition.name))
            .map(|definition| (definition.name.clone(), definition.description.clone()))
            .collect();
        if family.len() > mcp.search_threshold() {
            self.mcp_search = Some(McpSearch::new(family).gated_by(Arc::clone(mcp)));
        }
    }

    /// Whether `name` is `mcp_search` and this root searches.
    pub(super) fn is_mcp_search(&self, name: &str) -> bool {
        name == SEARCH_TOOL && self.mcp_search.is_some()
    }

    /// Whether the search withholds `name`: a family tool the model has not
    /// found. Always false for a root that does not search.
    pub(super) fn mcp_search_withholds(&self, name: &str) -> bool {
        self.mcp_search
            .as_ref()
            .is_some_and(|search| McpTools::owns(name) && !search.is_loaded(name))
    }

    /// The refusal for a call the door turned away: a family tool the search
    /// has not loaded is told how to find it; everything else is unknown.
    pub(super) fn refusal_for(&self, name: &str) -> ToolError {
        match &self.mcp_search {
            Some(search) if search.knows(name) && !search.is_loaded(name) => ToolError::Runner(
                format!("{name} is not loaded: call mcp_search with words from its name first"),
            ),
            _ => ToolError::UnsupportedTool,
        }
    }

    /// The searching advertisement: the composed definitions this run has
    /// reached, without the family, then `mcp_search`, then the loaded tools.
    pub(super) fn searching_definitions(&self, search: &McpSearch) -> Vec<ToolDefinition> {
        let mut advertised: Vec<ToolDefinition> = self
            .defs
            .iter()
            .filter(|definition| {
                !McpTools::owns(&definition.name) && self.advertises(&definition.name)
            })
            .cloned()
            .collect();
        advertised.push(McpSearch::definition());
        for name in search.loaded() {
            if self.advertises(&name)
                && let Some(definition) = self.defs.iter().find(|d| d.name == name)
            {
                advertised.push(definition.clone());
            }
        }
        advertised
    }
}
