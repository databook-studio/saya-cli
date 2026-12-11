//! Dispatches a read-only agent tool call to its connection and records an
//! observation of what it touched. The recording lives here, beside the
//! dispatch, because this is the only place that knows the tool name, the SQL,
//! the target connection, and the result together (spec §3).

use saya_agent::ToolError;

use super::DatabaseTools;
use super::definitions::validate_arguments;
use super::sql;

impl DatabaseTools {
    /// Dispatches a read-only agent tool call to its selected connection.
    //
    // `pub(in crate::agent::tools)` so the sibling `executor` module (which
    // implements `ToolExecutor for DatabaseTools`) can call it; this matches the
    // visibility the method had when it lived directly in `mod.rs`.
    pub(in crate::agent::tools) async fn execute_read_only(
        &self,
        name: &str,
        arguments: serde_json::Value,
        context: saya_agent::ToolExecutionContext,
    ) -> Result<serde_json::Value, ToolError> {
        // Contract tools have their own argument validation and execution
        // (sibling concern) and never reach a connector; route them before the
        // database-tool validation, which would reject their names.
        //
        // Contract tool calls record NOTHING. An observation about reading
        // memory is not evidence about a database object, and recording it would
        // let memory reinforce itself (spec §3). This early return is the whole
        // of that rule: no recording, ever, for `contract_search`/`contract_read`.
        if sql::is_contract_tool(name) {
            return sql::execute_contract_tool(self, name, arguments).await;
        }
        if super::super::workspace::is_tool_name(name) {
            return super::super::workspace::execute_with_context(self, name, &arguments, context)
                .await;
        }
        validate_arguments(name, &arguments)?;
        // The clarification ask resolves after argument validation and
        // before connection resolution: it touches no connection, no
        // database, and records nothing — the loop validates the bounds and
        // ends the turn on the call, and this arm answers a directly-reached
        // call with the short result the model receives. Like the contract
        // tools it records NOTHING: an ask is not evidence about a database
        // object.
        if crate::agent::tools::clarification::is_ask(name) {
            return Ok(crate::agent::tools::clarification::result());
        }
        sql::execute(self, name, arguments, context).await
    }
}
