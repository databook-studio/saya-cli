use crate::ToolDefinition;
use serde_json::Value;

/// The completion summaries reported for a tool call, derived from the
/// call's definition: the definition's own `completion` text when it
/// declares one — a tool whose action is neither a read-only database read
/// nor a local-state write (e.g. one that writes a file and opens a browser)
/// states what it actually did — otherwise the generic wording keyed on the
/// declared `read_only`. A write tool (`read_only: false`, e.g. one that
/// persists a candidate claim) must not read as a "read-only" completion —
/// that would be a false statement in the feature whose pitch is that it
/// does not overstate what it knows. The failure summary keeps the word
/// "failed" for a useful model-facing explanation. Turn-tool metadata and
/// failure memory use the typed execution outcome instead of interpreting
/// that wording. `None` (no definition found) falls back to the write
/// wording, matching the pre-definition lookup behavior for a call whose
/// definition is absent.
pub(super) fn completion_summaries(
    definition: Option<&ToolDefinition>,
    name: &str,
    arguments: &Value,
    result: Option<&Value>,
) -> (String, String) {
    let read_only = definition.is_some_and(|definition| definition.read_only);
    let (completed, failed) = if read_only {
        (
            "read-only database tool completed",
            "read-only database tool failed",
        )
    } else {
        ("local-state write completed", "local-state write failed")
    };
    match definition.and_then(|definition| definition.completion.as_deref()) {
        Some(text) => (
            completion_detail(name, text, arguments, result, false),
            completion_detail(name, text, arguments, result, true),
        ),
        None => (completed.to_owned(), failed.to_owned()),
    }
}

/// Shapes one completion summary for the covered tools,
/// leaving every other tool's text byte-exact.
///
/// `write` names the file from the call's `path` argument
/// (`notes.md written`); `edit` names the file from `path` plus
/// the edit's own completion (`notes.md edited`); `run_command` names the
/// program from `program` plus the outcome from the tool result's `exit_code`
/// (`pytest exited 1`); `skill` names the skill from `name`
/// (`release-notes skill loaded`) and, when the call read one of its files,
/// that file from `file` (`style.md read from release-notes skill`), each
/// echoed at most [`MAX_ECHOED_CHARS`] characters.
/// The failure arm never carries the success completion text: with a key
/// fact it reads `failed <key fact>` (e.g. `failed notes.md`,
/// `failed pytest`), and without one it reads `failed <name>` — both keep
/// the substring "failed" without reusing the success verb. A failed host
/// call must not read as
/// `failed to complete: host command ran` (failed *and* "ran").
///
/// Only the model-supplied arguments and the tool's own typed result feed
/// the key fact — never stdout/stderr or file content — so the detail rides
/// the same redaction the rest of the output does: there is no tool output
/// in the line to redact. A success carries no reason beyond the key fact:
/// the `Err` path reaches `completion_summaries` with `result: None`, so no
/// exit code is reachable there (a non-zero exit is an `Ok` outcome, not a
/// failure), and the `ToolError` text itself is appended to the generic
/// failure summary separately in [`execute`] (bounded, redacted) rather than
/// threaded through these summaries — a bare `failed <key fact>` is the
/// honest form here. Uncovered tools fall
/// back to the existing text untouched; a covered tool missing its key still
/// must not reuse the success text, so it reads `failed <name>`.
fn completion_detail(
    name: &str,
    base: &str,
    arguments: &Value,
    result: Option<&Value>,
    failed: bool,
) -> String {
    if failed {
        let key: Option<String> = match name {
            "write" | "edit" | "create_document" => arguments
                .get("path")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            "run_command" => arguments
                .get("program")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            "skill" => echoed(arguments, "name"),
            _ => None,
        };
        return match (name, key) {
            ("write" | "edit" | "create_document" | "run_command" | "skill", Some(key)) => {
                format!("failed {key}")
            }
            ("write" | "edit" | "create_document" | "run_command" | "skill" | "helpers", None) => {
                format!("failed {name}")
            }
            (_, _) => format!("failed to complete: {base}"),
        };
    }
    let key = match name {
        "write" | "create_document" => arguments
            .get("path")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(|path| format!("{path} written")),
        "edit" => arguments
            .get("path")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(|path| format!("{path} edited")),
        "run_command" => arguments
            .get("program")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(|program| {
                let outcome = match result.and_then(|value| value.get("exit_code")) {
                    Some(Value::Number(code)) => code
                        .as_i64()
                        .map(|code| format!("exited {code}"))
                        .unwrap_or_else(|| "ran".to_owned()),
                    _ => "ran".to_owned(),
                };
                format!("{program} {outcome}")
            }),
        "skill" => echoed(arguments, "name").map(|skill| match echoed(arguments, "file") {
            Some(file) => format!("{file} read from {skill} skill"),
            None => format!("{skill} skill loaded"),
        }),
        "helpers" => Some(helpers_detail(arguments, result)),
        _ => None,
    };
    match key {
        Some(key) => key,
        None => base.to_owned(),
    }
}

/// The most characters of a model-supplied name a completion line echoes.
const MAX_ECHOED_CHARS: usize = 64;

/// The string argument `key`, when present and non-empty, cut to
/// [`MAX_ECHOED_CHARS`] characters (with an ellipsis when cut).
fn echoed(arguments: &Value, key: &str) -> Option<String> {
    let text = arguments
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())?;
    let mut shown: String = text.chars().take(MAX_ECHOED_CHARS).collect();
    if text.chars().nth(MAX_ECHOED_CHARS).is_some() {
        shown.push('…');
    }
    Some(shown)
}

/// Why one of the helpers of a call did not finish, or `None` when all did.
fn unfinished_helper(result: Option<&Value>) -> Option<&'static str> {
    let items = result?.as_array()?;
    let ended = |item: &&Value| {
        let outcome = item.get("outcome").and_then(Value::as_str);
        outcome.is_some_and(|outcome| outcome != "completed")
    };
    let item = items.iter().find(ended)?;
    let is = |key: &str, word: &str| item.get(key).and_then(Value::as_str) == Some(word);
    Some(if is("failure_class", "cost") {
        ": a spending limit stopped it"
    } else if is("outcome", "cancelled") {
        ": it was stopped"
    } else {
        ""
    })
}

/// The `helpers` step: a background call says it started (naming the agent when
/// the result does); a foreground call says it finished, counting the helpers
/// when the result lists several.
fn helpers_detail(arguments: &Value, result: Option<&Value>) -> String {
    if arguments.get("background").and_then(Value::as_bool) == Some(true) {
        let agent = result.map(|value| echoed(value, "agent")).unwrap_or(None);
        return match agent {
            Some(agent) => format!("{agent} started in background"),
            None => "helper started in background".to_owned(),
        };
    }
    if let Some(why) = unfinished_helper(result) {
        return format!("helper failed to finish{why}");
    }
    match result {
        Some(Value::Array(items)) if items.len() > 1 => {
            format!("{} helpers finished", items.len())
        }
        _ => "helper finished".to_owned(),
    }
}
