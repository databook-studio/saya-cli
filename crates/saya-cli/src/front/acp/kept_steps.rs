//! The steps of the turn in flight, as the record keeps them, and how a load
//! replays them. A step states what the host was shown, never a call's
//! arguments, output or contents.

use saya_store::{RedactedStep, RedactedTurn, STEPS_PER_TURN_MAX, StepStatus};
use serde_json::{Value, json};

use super::approval;
use super::tool_kind::{kind_of, title_of};

/// The longest command kept, in characters.
const COMMAND_CHARS: usize = 512;

#[derive(Default)]
pub(super) struct Kept {
    steps: Vec<RedactedStep>,
    dropped: u32,
}

impl Kept {
    pub(super) fn requested(&mut self, id: &str, tool: &str, arguments: &Value) {
        let text = |key: &str| arguments.get(key).and_then(Value::as_str);
        let path = text("path").filter(|path| !path.is_empty() && path.len() <= 1024);
        let change = (kind_of(tool) == "edit")
            .then(|| crate::change_diff::of(arguments))
            .flatten();
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        self.steps.push(RedactedStep {
            id: id.to_owned(),
            kind: kind_of(tool).to_owned(),
            title: stored_title(tool, arguments, path),
            status: StepStatus::Unfinished,
            paths: path.map(saya_types::redact).into_iter().collect(),
            lines_added: change.as_ref().map(|diff| count(diff.added)),
            lines_removed: change.as_ref().map(|diff| count(diff.removed)),
            command: (tool == "shell")
                .then(|| text("command").map(cut_command))
                .flatten(),
        });
        if self.steps.len() > STEPS_PER_TURN_MAX {
            self.steps.remove(0);
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    pub(super) fn settled(&mut self, id: &str, status: StepStatus) {
        if let Some(step) = self.steps.iter_mut().rev().find(|step| step.id == id) {
            step.status = status;
            if status != StepStatus::Completed {
                step.lines_added = None;
                step.lines_removed = None;
            }
        }
    }

    /// The turn's steps and how many older ones were dropped, taken once.
    pub(super) fn take(&mut self) -> (Vec<RedactedStep>, u32) {
        (
            std::mem::take(&mut self.steps),
            std::mem::take(&mut self.dropped),
        )
    }
}

/// The command as the approval states it: no control characters, no secrets,
/// cut with a mark.
fn cut_command(command: &str) -> String {
    let safe = approval::safe(command);
    let kept: String = safe.chars().take(COMMAND_CHARS).collect();
    if kept.len() < safe.len() {
        format!("{kept}{}", approval::CUT)
    } else {
        kept
    }
}

/// The title a step keeps. The live title of a query, a search or a fetch
/// states the statement, pattern or address it was given; the kept one does not.
fn stored_title(tool: &str, arguments: &Value, path: Option<&str>) -> String {
    let named = |verb: &str, words: Option<&str>| match words {
        Some(words) => format!("{verb} {}", saya_types::redact(words)),
        None => verb.to_owned(),
    };
    let text = |key: &str| arguments.get(key).and_then(Value::as_str);
    let title = match tool {
        "shell" => title_of(tool, arguments),
        "read" => named("Read", path),
        "write" | "edit" | "notebook_edit" => named("Edit", path),
        "create_document" => named("Create", path),
        "delete" => named("Delete", path),
        "list" | "glob" | "grep" | "mcp_search" => "Search".to_owned(),
        "bounded_sql_query" => named("Query", text("connection")),
        "bounded_sql_query_all" => "Query all databases".to_owned(),
        "result_shape" | "column_health" | "join_check" => "Check data".to_owned(),
        "schema_discovery" => "Read schema".to_owned(),
        "web_fetch" => named("Fetch", text("url").map(host)),
        "web_search" => "Search web".to_owned(),
        other => other.to_owned(),
    };
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The host of a URL: no scheme, path, query or sign-in part.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    authority.rsplit('@').next().unwrap_or(authority)
}

/// The number the newest call id of `turns` carries: live ids start past it.
pub(super) fn last_call_number(turns: &[RedactedTurn]) -> u64 {
    turns
        .iter()
        .flat_map(|turn| &turn.steps)
        .filter_map(|step| step.id.strip_prefix("call-")?.parse().ok())
        .max()
        .unwrap_or(0)
}

/// The `tool_call` updates that show a recorded turn's steps again.
pub(super) fn replayed(turn: &RedactedTurn, message: usize) -> Vec<Value> {
    turn.steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let mut meta = super::messages::meta(message);
            let saya = &mut meta["saya"];
            saya["replayed"] = json!(true);
            if let Some(added) = step.lines_added {
                saya["linesAdded"] = json!(added);
            }
            if let Some(removed) = step.lines_removed {
                saya["linesRemoved"] = json!(removed);
            }
            if let Some(command) = &step.command {
                saya["command"] = json!(command);
            }
            if index == 0 && turn.steps_dropped > 0 {
                saya["stepsDropped"] = json!(turn.steps_dropped);
            }
            let locations: Vec<Value> = step
                .paths
                .iter()
                .map(|path| json!({"path": path}))
                .collect();
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": step.id,
                "title": step.title,
                "kind": step.kind,
                "status": match step.status {
                    StepStatus::Completed => "completed",
                    StepStatus::Failed | StepStatus::Unfinished => "failed",
                },
                "locations": locations,
                "_meta": meta,
            })
        })
        .collect()
}
