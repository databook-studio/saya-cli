use super::invalid_reason;
use crate::{LocalStateEffect, ToolCall, ToolConcurrency, ToolDefinition, ToolEffect};

fn definition(name: &str) -> ToolDefinition {
    ToolDefinition {
        name: name.into(),
        description: "d".into(),
        read_only: true,
        parameters: serde_json::json!({"type": "object"}),
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: LocalStateEffect::None,
        },
        concurrency: ToolConcurrency::Serial,
        completion: None,
    }
}

fn call(name: &str) -> ToolCall {
    ToolCall {
        id: "1".into(),
        name: name.into(),
        arguments: serde_json::json!({}),
    }
}

/// Without a search tool the refusal is exactly what it always was, so a
/// normal turn's bytes do not change.
#[test]
fn an_unknown_name_is_refused_with_the_available_list_only() {
    let reason = invalid_reason(&call("mcp__files__read"), &[definition("read")]).expect("refused");
    assert_eq!(
        reason,
        "unknown tool 'mcp__files__read'; available tools: read"
    );
}

/// With `mcp_search` on offer, a call to an unadvertised `mcp__` name is told
/// where to find it.
#[test]
fn an_unadvertised_mcp_name_is_pointed_at_the_search_tool() {
    let tools = [definition("read"), definition("mcp_search")];
    let reason = invalid_reason(&call("mcp__files__read"), &tools).expect("refused");
    assert_eq!(
        reason,
        "unknown tool 'mcp__files__read'; available tools: read, mcp_search. Find it with \
         mcp_search first."
    );
}

/// The hint is for `mcp__` names only: a hallucinated plain name is not an
/// MCP tool and gets no pointer, and a valid call is untouched.
#[test]
fn the_hint_is_only_for_mcp_names_and_only_for_refusals() {
    let tools = [definition("read"), definition("mcp_search")];
    let plain = invalid_reason(&call("grep"), &tools).expect("refused");
    assert!(!plain.contains("mcp_search first"), "{plain}");
    assert_eq!(invalid_reason(&call("read"), &tools), None);
    assert_eq!(invalid_reason(&call("mcp_search"), &tools), None);
}
