use crate::{ToolCall, ToolDefinition};

/// Why a tool call cannot run as requested, or `None` when it is valid.
///
/// Recoverable problems (unknown tool, non-object arguments) are fed back to
/// the model as a tool result so it can correct itself; aborting the whole
/// run over one hallucinated name would waste the entire multi-turn effort.
/// A call with no id cannot anchor a well-formed tool message, so the caller
/// treats that case as fatal regardless of the reason returned here.
pub(in crate::loop_runner) fn invalid_reason(
    call: &ToolCall,
    definitions: &[ToolDefinition],
) -> Option<String> {
    if !call.name.is_empty() && definitions.iter().any(|tool| tool.name == call.name) {
        if call.arguments.is_object() {
            return None;
        }
        return Some("arguments must be a JSON object".into());
    }
    let available = definitions
        .iter()
        .map(|tool| tool.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut reason = format!("unknown tool '{}'; available tools: {available}", call.name);
    // A name from a searchable family that was not advertised is not a
    // hallucination to give up on: the tool exists, and the search finds it.
    if call.name.starts_with(MCP_NAME_PREFIX)
        && definitions.iter().any(|tool| tool.name == MCP_SEARCH)
    {
        reason.push_str(". Find it with mcp_search first.");
    }
    Some(reason)
}

/// The prefix every MCP tool name carries, and the tool that finds one.
const MCP_NAME_PREFIX: &str = "mcp__";
const MCP_SEARCH: &str = "mcp_search";

#[cfg(test)]
#[path = "validity_tests.rs"]
mod tests;
