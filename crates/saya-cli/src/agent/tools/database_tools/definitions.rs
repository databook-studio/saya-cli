#[cfg(any(feature = "databases", test))]
use saya_agent::ToolDefinition;
use saya_agent::ToolError;
#[cfg(feature = "databases")]
use saya_agent::{LocalStateEffect, ToolConcurrency, ToolEffect};

use super::DatabaseTools;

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
    #[cfg(any(feature = "databases", test))]
    pub(crate) fn definitions(
        allow_query_data: bool,
        has_state_store: bool,
        permit_candidate_writes: bool,
        permit_workspace_writes: bool,
    ) -> Vec<ToolDefinition> {
        #[cfg(feature = "databases")]
        let mut tools = schema_discovery_definition();
        #[cfg(not(feature = "databases"))]
        let mut tools: Vec<ToolDefinition> = Vec::new();
        super::super::workspace::append_definitions(&mut tools, permit_workspace_writes);
        #[cfg(feature = "databases")]
        append_query_tools(&mut tools, connection_prop(), allow_query_data);
        #[cfg(feature = "databases")]
        append_answer_tools(&mut tools, allow_query_data);
        #[cfg(not(feature = "databases"))]
        let _ = (allow_query_data, has_state_store);
        // Contract tools are a sibling concern (see `knowledge`); they are
        // appended here so the agent receives one flat definition list, matching
        // how this function is assembled for the database tools.
        #[cfg(feature = "databases")]
        tools.extend(crate::agent::tools::knowledge::contract_tool_definitions(
            allow_query_data,
            has_state_store,
        ));
        // The notebook edit goes last: it is the one workspace write added
        // after this surface's tool order was fixed, and a name appended at
        // the end leaves every earlier tool's position — and so the request's
        // cached prefix — exactly as it was.
        super::super::workspace::append_notebook_edit(&mut tools, permit_workspace_writes);
        let _ = permit_candidate_writes;
        tools
    }
}

#[cfg(feature = "databases")]
fn connection_prop() -> serde_json::Value {
    serde_json::json!({
        "type": "string",
        "description": "Optional. Name of the database connection to target; defaults to the primary. Available connections and their dialects are listed in the system context."
    })
}

#[cfg(feature = "databases")]
fn schema_discovery_definition() -> Vec<ToolDefinition> {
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

#[cfg(feature = "databases")]
include!("definitions/queries.rs");
#[cfg(feature = "databases")]
include!("definitions/answer.rs");

pub(super) fn validate_arguments(
    name: &str,
    arguments: &serde_json::Value,
) -> Result<(), ToolError> {
    if super::super::workspace::is_tool_name(name) {
        return super::super::workspace::validate_arguments(name, arguments);
    }
    let object = arguments.as_object().ok_or(ToolError::ArgumentsNotObject)?;
    let (allowed, requires_sql) = match name {
        "request_clarification" => (&["question", "options"][..], false),
        #[cfg(feature = "databases")]
        "schema_discovery" => (&["connection"][..], false),
        #[cfg(feature = "databases")]
        "bounded_sql_query" => (&["connection", "sql"][..], true),
        #[cfg(feature = "databases")]
        "bounded_sql_query_all" => (&["sql"][..], true),
        #[cfg(feature = "databases")]
        "result_shape" => (&["connection", "sql"][..], true),
        #[cfg(feature = "databases")]
        "column_health" => (&["connection", "sql"][..], true),
        #[cfg(feature = "databases")]
        "join_check" => (&["connection", "sql"][..], true),
        #[cfg(feature = "databases")]
        "designate_answer" => (&["sql"][..], true),
        _ => return Err(ToolError::UnsupportedTool),
    };
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(ToolError::UnsupportedProperty);
    }
    if object
        .get("connection")
        .is_some_and(|connection| !connection.is_string())
    {
        return Err(ToolError::ConnectionNotString);
    }
    if requires_sql && !object.get("sql").is_some_and(serde_json::Value::is_string) {
        return Err(ToolError::SqlNotString);
    }
    Ok(())
}

#[cfg(test)]
#[cfg(feature = "databases")]
mod tests {
    use super::*;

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
