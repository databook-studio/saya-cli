//! Without the `databases` feature the root tool executor has no SQL tools:
//! the same seams `sql.rs` states, empty.

use saya_agent::ToolError;

use super::DatabaseTools;

/// Nothing the SQL tools would hold.
pub(in crate::agent::tools) struct SqlParts;

impl SqlParts {
    pub(in crate::agent::tools) fn bare() -> Self {
        Self
    }
}

impl DatabaseTools {
    /// The workspace tool definitions: the only tools this build advertises.
    #[cfg(test)]
    pub(crate) fn definitions(
        _allow_query_data: bool,
        _has_state_store: bool,
        _permit_candidate_writes: bool,
        permit_workspace_writes: bool,
    ) -> Vec<saya_agent::ToolDefinition> {
        let mut tools = Vec::new();
        super::super::workspace::append_definitions(&mut tools, permit_workspace_writes);
        super::super::workspace::append_notebook_edit(&mut tools, permit_workspace_writes);
        tools
    }

    /// The constructor the workspace-tool tests share: they exercise files, not
    /// connections, so without a database there is nothing to hand it.
    #[cfg(test)]
    pub(crate) fn with_registry(
        _registry: crate::connection::ConnectionRegistry,
        _max_rows: usize,
        _allow_query_data: bool,
        _state_db: Option<saya_store::SqliteStateStore>,
    ) -> Self {
        Self::assemble(SqlParts::bare(), None)
    }
}

pub(in crate::agent::tools) fn argument_shape(
    _name: &str,
) -> Option<(&'static [&'static str], bool)> {
    None
}

pub(in crate::agent::tools) fn is_contract_tool(_name: &str) -> bool {
    false
}

pub(in crate::agent::tools) async fn execute_contract_tool(
    _tools: &DatabaseTools,
    _name: &str,
    _arguments: serde_json::Value,
) -> Result<serde_json::Value, ToolError> {
    Err(ToolError::UnsupportedTool)
}

/// No SQL tool exists, so a call that reaches here is unsupported.
pub(in crate::agent::tools) async fn execute(
    _tools: &DatabaseTools,
    _name: &str,
    _arguments: serde_json::Value,
    _context: saya_agent::ToolExecutionContext,
) -> Result<serde_json::Value, ToolError> {
    Err(ToolError::UnsupportedTool)
}
