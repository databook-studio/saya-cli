//! What a permission request states about its call, built from the call's own
//! arguments so a person sees exactly what they approve in any client: a
//! one-line `title` (the command, the statement, or the file with its verb),
//! the whole change or facts in `content`, and the arguments in `rawInput`.
//! Everything is redacted; what is cut says so.

use serde_json::{Map, Value, json};

use super::tool_kind::kind_of;
use super::tool_report::{diff_of, redact_leaves};
use crate::agent::tools::shell_policy::sanitise_prompt_text;
use crate::chat::Question;

#[path = "approval/visible.rs"]
mod visible;
pub(in crate::front::acp) use visible::cleaned;

/// The longest title, in characters.
const MAX_TITLE: usize = 200;
/// The largest `rawInput`, serialized: the bound of a reported call's.
const MAX_RAW: usize = 2 * 1024;
/// The most of a changing call's arguments its content repeats, in characters.
const MAX_ARGUMENTS: usize = 4 * 1024;
/// The mark a cut `rawInput` string ends with.
pub(super) const CUT: &str = " … [cut]";

pub(super) struct Shown {
    pub(super) title: String,
    pub(super) kind: &'static str,
    pub(super) content: Value,
    /// Said when a character had to be replaced to draw the request.
    pub(super) note: Option<Value>,
    pub(super) raw_input: Option<Value>,
}

/// `tool` is the reported call's name, empty when there is none (a worker's
/// call): the kind is then read off the arguments.
pub(super) fn shown(tool: &str, question: &Question) -> Shown {
    let empty = Value::Null;
    let call = question.call.as_deref().unwrap_or(&empty);
    let kind = match kind_of(tool) {
        "other" => kind_from(call, &question.caller),
        known => known,
    };
    Shown {
        title: title(kind, call, question),
        kind,
        content: cleaned(&content(call, question)),
        note: visible::note(call, question),
        raw_input: raw_input(call).map(|raw| cleaned(&raw)),
    }
}

fn string<'a>(call: &'a Value, key: &str) -> Option<&'a str> {
    call.get(key).and_then(Value::as_str)
}

fn kind_from(call: &Value, caller: &str) -> &'static str {
    if call.get("mcp_call").is_some() {
        "other"
    } else if string(call, "command").is_some() {
        "execute"
    } else if string(call, "path").is_some() {
        path_kind(call, caller)
    } else if string(call, "url").is_some() {
        "fetch"
    } else {
        "other"
    }
}

/// A file call with no reported tool: a change states what it writes; one that
/// names only a path is a removal when the write family asks, else a read.
fn path_kind(call: &Value, caller: &str) -> &'static str {
    let names_only_the_path = call.as_object().is_some_and(|map| {
        map.keys()
            .all(|key| matches!(key.as_str(), "path" | "expected_digest" | "recursive"))
    });
    let caller = caller.to_ascii_lowercase();
    if !names_only_the_path {
        "edit"
    } else if caller.contains("workspace file") || caller.contains("git") {
        "delete"
    } else {
        "read"
    }
}

/// `text` as it may be shown: no control characters, no secrets.
pub(super) fn safe(text: &str) -> String {
    saya_types::redact(&sanitise_prompt_text(text))
}

fn title(kind: &str, call: &Value, question: &Question) -> String {
    if let Some(command) = string(call, "command") {
        return headline(&safe(command), "command");
    }
    if let Some(sql) = string(call, "sql") {
        return headline(&safe(sql), "statement");
    }
    if let Some(path) = string(call, "path") {
        let verb = match kind {
            "delete" => "Delete",
            "read" => "Read",
            _ if call.get("content").is_some() => "Write",
            _ => "Edit",
        };
        return headline(&format!("{verb} {}", safe(path)), "path");
    }
    if let Some(url) = string(call, "url") {
        return headline(&format!("GET {}", safe(url)), "URL");
    }
    let facts = saya_types::redact(&question.facts);
    if call.get(crate::chat::MCP_CALL).is_some() {
        // The lines after the first name the server, and are in the content.
        return headline(facts.lines().next().unwrap_or_default(), "text");
    }
    if facts.trim().is_empty() {
        headline(&safe(&question.caller), "text")
    } else {
        headline(&facts, "text")
    }
}

/// The first line of `text` within the title bound, saying what it leaves out.
fn headline(text: &str, what: &str) -> String {
    let mut lines = text.trim().lines();
    let first = lines.next().unwrap_or_default().trim_end();
    let more = lines.count();
    let suffix = match more {
        0 => String::new(),
        1 => " … (+1 more line)".to_owned(),
        more => format!(" … (+{more} more lines)"),
    };
    if first.chars().count() + suffix.chars().count() <= MAX_TITLE {
        return format!("{first}{suffix}");
    }
    let suffix = format!("… (cut, full {what} below)");
    let keep = MAX_TITLE - suffix.chars().count();
    format!("{}{suffix}", first.chars().take(keep).collect::<String>())
}

/// The change as a diff, the way a reported edit carries it; else the facts
/// whole, with the diff rows and arguments the facts do not show.
fn content(call: &Value, question: &Question) -> Value {
    let diff = string(call, "path").and_then(|path| diff_of(path, call));
    let omitted = match diff {
        Some(Ok(diff)) => return diff,
        Some(Err(omitted)) => Some(omitted),
        None => None,
    };
    let mut text = saya_types::redact(&question.facts);
    if text.trim().is_empty() {
        text = safe(&question.caller);
    }
    if !question.change.is_empty() {
        text.push('\n');
        text.push_str(&saya_types::redact(&question.change.join("\n")));
    }
    let unshown = string(call, "path").is_some()
        && question.change.is_empty()
        && call.as_object().is_some_and(|map| map.len() > 1);
    if unshown {
        let arguments = redacted(call).unwrap_or_else(|| redact_leaves(call));
        let (arguments, cut) = cut_to(&arguments.to_string(), MAX_ARGUMENTS);
        text.push_str("\narguments: ");
        text.push_str(&arguments);
        if cut {
            text.push_str(CUT);
        }
    }
    if let Some(omitted) = omitted {
        text.push('\n');
        text.push_str(&omitted);
    }
    json!({"type": "content", "content": {"type": "text", "text": text}})
}

/// The server an MCP call goes to, for `_meta.saya.mcp`.
pub(super) fn mcp(question: &Question) -> Option<Value> {
    let call = question.call.as_deref()?.get(crate::chat::MCP_CALL)?;
    let mut named = Map::new();
    for (key, from) in [
        ("server", "server"),
        ("host", "host"),
        ("tool", "own_name"),
        ("title", "title"),
    ] {
        if let Some(words) = string(call, from) {
            named.insert(key.to_owned(), json!(safe(words)));
        }
    }
    (!named.is_empty()).then(|| cleaned(&named.into()))
}

fn cut_to(text: &str, max: usize) -> (String, bool) {
    let kept: String = text.chars().take(max).collect();
    let cut = kept.len() < text.len();
    (kept, cut)
}

/// `value` redacted both as one JSON text (so a secret under a telling key is
/// caught) and leaf by leaf. `None` when the first leaves no JSON.
fn redacted(value: &Value) -> Option<Value> {
    let whole = saya_types::redact(&value.to_string());
    serde_json::from_str(&whole).ok().map(|v| redact_leaves(&v))
}

fn raw_input(call: &Value) -> Option<Value> {
    let mut raw = match call.get("mcp_call") {
        Some(mcp) => mcp.get("arguments")?.clone(),
        None => call.as_object()?.clone().into(),
    };
    if let Some(map) = raw.as_object_mut() {
        if map.contains_key("command") {
            let cwd = map.remove("workdir").unwrap_or_else(|| ".".into());
            map.insert("cwd".to_owned(), cwd);
        }
        // The diff says what a file change writes.
        if map.contains_key("path") && crate::change_diff::sides(call).is_some() {
            *map = Map::from_iter([("path".to_owned(), map["path"].clone())]);
        }
    }
    let mut raw = redacted(&raw)?;
    if raw.to_string().len() <= MAX_RAW {
        return Some(raw);
    }
    // A command is stated cut rather than left out, and says that it is.
    let command = raw.get("command")?.as_str()?;
    let (command, _) = cut_to(command, MAX_RAW / 4);
    raw = json!({"command": format!("{command}{CUT}"), "cwd": raw["cwd"], "truncated": true});
    (raw.to_string().len() <= MAX_RAW).then_some(raw)
}

#[cfg(test)]
#[path = "approval_shape_tests.rs"]
mod shape_tests;
