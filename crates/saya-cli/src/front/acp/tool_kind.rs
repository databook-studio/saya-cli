//! How a tool call reads to an editor: its kind, its title and where it
//! points. Pure: a function of the tool's name and arguments, nothing else.

use serde_json::{Value, json};

use crate::front::{Step, StepState, step_fact};

/// The longest title sent, in characters.
const MAX_TITLE: usize = 200;

/// The protocol's tool kind for one of Saya's tools. Anything not named here
/// (the SQL tools, helpers, a tool added later) is `other`, so a new tool is
/// reported truthfully before this table learns it.
pub(super) fn kind_of(tool: &str) -> &'static str {
    match tool {
        "read" | "read_attachment" | "list" | "glob" | "skill" => "read",
        "grep" | "mcp_search" => "search",
        "edit" | "write" | "notebook_edit" | "create_document" => "edit",
        "delete" => "delete",
        "shell" => "execute",
        "web_fetch" | "web_search" => "fetch",
        _ => "other",
    }
}

/// Whether the call's arguments may be sent as `rawInput`: never for a shell
/// command or SQL (their one-line title already says what ran, redacted), and
/// never for a file change (its diff says it).
pub(super) fn sends_raw_input(tool: &str) -> bool {
    !matches!(
        tool,
        "shell"
            | "bounded_sql_query"
            | "bounded_sql_query_all"
            | "result_shape"
            | "column_health"
            | "join_check"
            | "edit"
            | "write"
            | "notebook_edit"
            | "create_document"
    )
}

/// The one-line, redacted, bounded title of a call: the same words the
/// terminal's step line uses.
pub(super) fn title_of(tool: &str, arguments: &Value) -> String {
    let step = Step {
        tool: tool.to_owned(),
        arguments: arguments.clone(),
        state: StepState::Running,
        output: None,
    };
    let title = saya_types::redact(&step_fact(&step, None));
    title.chars().take(MAX_TITLE).collect()
}

/// The file the call names, as a protocol location.
pub(super) fn locations_of(arguments: &Value) -> Value {
    match arguments.get("path").and_then(Value::as_str) {
        Some(path) if !path.is_empty() && path.len() <= 1024 => json!([{ "path": path }]),
        _ => json!([]),
    }
}
