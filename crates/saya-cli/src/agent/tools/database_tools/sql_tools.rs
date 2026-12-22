//! The SQL tools as the root executor sees them: what they advertise, the
//! argument shapes they accept, and where a call to one is routed.

use saya_agent::{ToolDefinition, ToolError};

use super::definitions_answer::append_answer_tools;
use super::definitions_queries::append_query_tools;
use super::{ObservationOutcome, ToolObservation};
use crate::agent::tools::database_tools::DatabaseTools;
use crate::agent::tools::knowledge::contract_tool_definitions;

fn connection_prop() -> serde_json::Value {
    serde_json::json!({
        "type": "string",
        "description": "Optional. Name of the database connection to target; defaults to the primary. Available connections and their dialects are listed in the system context."
    })
}

/// `schema_discovery`, which leads the advertised list.
pub(in crate::agent::tools) fn leading_definitions() -> Vec<ToolDefinition> {
    use saya_agent::{LocalStateEffect, ToolConcurrency, ToolEffect};
    vec![ToolDefinition {
        name: "schema_discovery".into(),
        description: "Inspect the selected database schema without changing data.".into(),
        read_only: true,
        parameters: serde_json::json!({
            "type": "object",
            "properties": {
                "connection": connection_prop()
            },
            "additionalProperties": false
        }),
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: LocalStateEffect::None,
        },
        concurrency: ToolConcurrency::Serial,
        completion: None,
    }]
}

/// The query, answer and contract tools, which follow the workspace tools.
pub(in crate::agent::tools) fn append_definitions(
    tools: &mut Vec<ToolDefinition>,
    allow_query_data: bool,
    has_state_store: bool,
) {
    append_query_tools(tools, connection_prop(), allow_query_data);
    append_answer_tools(tools, allow_query_data);
    // Contract tools are a sibling concern (see `knowledge`); they are
    // appended here so the agent receives one flat definition list, matching
    // how this function is assembled for the database tools.
    tools.extend(contract_tool_definitions(allow_query_data, has_state_store));
}

/// The properties a SQL tool accepts, and whether it needs `sql`.
pub(in crate::agent::tools) fn argument_shape(
    name: &str,
) -> Option<(&'static [&'static str], bool)> {
    Some(match name {
        "schema_discovery" => (&["connection"], false),
        "bounded_sql_query" | "result_shape" | "column_health" | "join_check" => {
            (&["connection", "sql"], true)
        }
        "bounded_sql_query_all" => (&["sql"], true),
        "designate_answer" => (&["sql"], true),
        _ => return None,
    })
}

/// Whether `name` is a contract tool: validated and run beside the SQL tools,
/// and recording nothing.
pub(in crate::agent::tools) fn is_contract_tool(name: &str) -> bool {
    matches!(name, "contract_search" | "contract_read")
}

pub(in crate::agent::tools) async fn execute_contract_tool(
    tools: &DatabaseTools,
    name: &str,
    arguments: serde_json::Value,
) -> Result<serde_json::Value, ToolError> {
    tools.execute_contract_tool(name, arguments).await
}

/// Runs a SQL tool call: the data-sharing gate, then the selected connection.
pub(in crate::agent::tools) async fn execute(
    tools: &DatabaseTools,
    name: &str,
    arguments: serde_json::Value,
    context: saya_agent::ToolExecutionContext,
) -> Result<serde_json::Value, ToolError> {
    tools.execute_database_tool(name, arguments, context).await
}

impl DatabaseTools {
    /// Returns available database tool definitions. Contract read tools are
    /// appended only when a state store is present **and** database context is
    /// allowed; when the privacy gate forbids database context they are hidden
    /// rather than advertised as always-empty, matching the read-tool
    /// precedent. `permit_candidate_writes` gates nothing here: no tool
    /// declares `WriteCandidate` — proposals are extracted post-turn from the
    /// bounded turn record — so the flag is accepted only to keep the call
    /// sites unchanged. `permit_workspace_writes` gates `write` the
    /// hidden-not-advertised way: a write tool the model can see but never use
    /// wastes context and invites retries, so it is omitted until the run was
    /// constructed with workspace writes permitted.
    pub(crate) fn definitions(
        allow_query_data: bool,
        has_state_store: bool,
        permit_candidate_writes: bool,
        permit_workspace_writes: bool,
    ) -> Vec<ToolDefinition> {
        let mut tools = leading_definitions();
        crate::agent::tools::workspace::append_definitions(&mut tools, permit_workspace_writes);
        append_definitions(&mut tools, allow_query_data, has_state_store);
        // The notebook edit goes last: it is the one workspace write added
        // after this surface's tool order was fixed, and a name appended at
        // the end leaves every earlier tool's position — and so the request's
        // cached prefix — exactly as it was.
        crate::agent::tools::workspace::append_notebook_edit(&mut tools, permit_workspace_writes);
        let _ = permit_candidate_writes;
        tools
    }

    /// The database tools: the data-sharing gate, then the selected connection.
    pub(in crate::agent::tools) async fn execute_database_tool(
        &self,
        name: &str,
        arguments: serde_json::Value,
        context: saya_agent::ToolExecutionContext,
    ) -> Result<serde_json::Value, ToolError> {
        // The workspace tools are dispatched before connection resolution:
        // they read or write the run's workspace directory, not a database,
        // and a workspace-only run has no selected profile for
        // `registry.resolve` to fail on. Like the contract tools they record
        // NOTHING — an observation about a workspace file or path is not
        // evidence about a database object. (`write` reaches this
        // routing only when the loop's permit gate already allowed it; the
        // routing decides where it runs, never whether.)
        if matches!(
            name,
            "bounded_sql_query"
                | "bounded_sql_query_all"
                | "result_shape"
                | "column_health"
                | "join_check"
        ) && !self.sql.allow_query_data
        {
            // The data-sharing gate refuses a query tool before it touches a
            // database. This is the denial reachable from saya-cli: the agent
            // loop's user-approval denial lives in saya-agent and never reaches
            // this executor, so this is the boundary that records `Denied`.
            // A denied call leaves no positive evidence: no objects, no rows.
            self.record_denied(name);
            if name == super::SQL_EVENT_TOOL {
                self.sql_gate_refused(&arguments).await;
            }
            return Err(ToolError::DataSharingDisabled);
        }
        if name == "bounded_sql_query_all" {
            let sql = arguments
                .get("sql")
                .and_then(serde_json::Value::as_str)
                .ok_or(ToolError::InvalidQueryArguments)?;
            return self.query_all(sql, &context).await;
        }
        let connection = arguments
            .get("connection")
            .and_then(serde_json::Value::as_str);
        let mut operation = self.sql.registry.resolve_for_operation(connection)?;
        operation.metrics = self.sql.metrics.as_deref();
        self.dispatch_data_tool(name, arguments, context, operation)
            .await
    }

    fn record_denied(&self, name: &str) {
        let Some(log) = &self.sql.observations else {
            return;
        };
        log.record(ToolObservation {
            tool: name.into(),
            outcome: ObservationOutcome::Denied,
            profile: None,
            objects: Vec::new(),
            columns: Vec::new(),
            row_count: None,
            truncated: None,
            references_partial: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saya_agent::ToolConcurrency;

    /// SQL operations share turn-scoped cancellation, observation, and capture
    /// state. Their advertised definitions must therefore stay serial even
    /// though the SQL safety layer admits read-only statements.
    #[test]
    fn query_definitions_stay_serial() {
        let definitions = DatabaseTools::definitions(true, false, false, false);
        for name in [
            "schema_discovery",
            "bounded_sql_query",
            "bounded_sql_query_all",
            "result_shape",
            "column_health",
            "join_check",
        ] {
            let definition = definitions
                .iter()
                .find(|definition| definition.name == name)
                .unwrap_or_else(|| panic!("{name} is advertised"));
            assert_eq!(definition.concurrency, ToolConcurrency::Serial, "{name}");
        }
    }
}
