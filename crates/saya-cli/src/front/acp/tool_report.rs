//! Tool calls as protocol updates: a `tool_call` when the call is requested, a
//! `tool_call_update` when it settles.
//!
//! The engine's events carry no call id, so ids are assigned here and a
//! settlement is paired with the oldest open call of the same tool (the order
//! the terminal's own transcript pairs them in). Every string that leaves is
//! redacted, one line where it is a title, and bounded.

use crate::front::acp::approval::cleaned;
use serde_json::{Value, json};

use saya_store::StepStatus;

use super::kept_steps::Kept;
use super::tool_kind::{kind_of, locations_of, sends_raw_input, title_of};
use crate::change_diff;
use crate::render::tool_groups::is_failure_summary;

/// The most text one update carries.
const MAX_TEXT: usize = 8 * 1024;
/// The most diffs one turn carries; the call after them is still reported.
const MAX_DIFFS: usize = 20;
/// The largest `rawInput` sent, serialized.
const MAX_RAW: usize = 2 * 1024;
/// Text beyond this is not even scanned for secrets: it is cut first.
const SCAN_LIMIT: usize = 16 * 1024;

pub(super) struct Open {
    pub(super) id: String,
    pub(super) tool: String,
    /// The editor allowed it: it is running, not waiting.
    granted: bool,
    /// The person said no to it.
    rejected: bool,
}

/// The calls of one session: the ids handed out and the calls still open.
#[derive(Default)]
pub(super) struct Calls {
    next: u64,
    pub(super) open: Vec<Open>,
    diffs: usize,
    /// What the record keeps of the turn's calls.
    pub(super) kept: Kept,
}

impl Calls {
    /// A new turn starts: its diff allowance is whole again.
    pub(super) fn new_turn(&mut self) {
        self.diffs = 0;
    }

    pub(super) fn requested(&mut self, tool: &str, arguments: &Value) -> Value {
        self.next += 1;
        let id = format!("call-{}", self.next);
        self.open.push(Open {
            id: id.clone(),
            tool: tool.to_owned(),
            granted: false,
            rejected: false,
        });
        self.kept.requested(&id, tool, arguments);
        let mut call = json!({
            "sessionUpdate": "tool_call",
            "toolCallId": id,
            "title": cleaned(&title_of(tool, arguments).into()),
            "kind": kind_of(tool),
            "status": "pending",
            "locations": locations_of(arguments),
        });
        if let Some(diff) = self.diff_content(tool, arguments) {
            call["content"] = json!([diff]);
        }
        if sends_raw_input(tool) {
            let raw = cleaned(&redact_leaves(arguments));
            if raw.to_string().len() <= MAX_RAW {
                call["rawInput"] = raw;
            }
        }
        call
    }

    pub(super) fn completed(
        &mut self,
        tool: &str,
        summary: &str,
        output: Option<&str>,
    ) -> Option<Value> {
        if tool == crate::plugins::editor::NAME {
            let (status, text) = editor_outcome(summary, output);
            return self.settle(tool, status, &text);
        }
        let status = if is_failure_summary(summary) {
            "failed"
        } else {
            "completed"
        };
        self.settle(
            tool,
            status,
            output.filter(|text| !text.is_empty()).unwrap_or(summary),
        )
    }

    /// The call a question being asked is about: the oldest one not yet granted.
    pub(super) fn awaiting(&self) -> Option<(String, String)> {
        let call = self.open.iter().find(|call| !call.granted)?;
        Some((call.id.clone(), call.tool.clone()))
    }

    /// The editor allowed `id`: the update that says it is running.
    pub(super) fn granted(&mut self, id: &str) -> Option<Value> {
        let call = self.open.iter_mut().find(|call| call.id == id)?;
        call.granted = true;
        Some(json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": id,
            "status": "in_progress",
        }))
    }

    /// The person said no to `id`, which the engine then reports as denied.
    pub(super) fn rejected(&mut self, id: &str) {
        if let Some(call) = self.open.iter_mut().find(|call| call.id == id) {
            call.rejected = true;
        }
    }

    /// Ids start past `last`, those a loaded record already holds.
    pub(super) fn after(&mut self, last: u64) {
        self.next = self.next.max(last);
    }

    /// A fresh id for a question that is about no reported call.
    pub(super) fn spare_id(&mut self) -> String {
        self.next += 1;
        format!("call-{}", self.next)
    }

    pub(super) fn denied(&mut self, tool: &str, reason: &str) -> Option<Value> {
        self.settle(tool, "failed", reason)
    }

    /// The turn was stopped: what it never settled says so. The kept step
    /// stays unfinished. The checklist is shown as the plan, not as a step.
    pub(super) fn abandoned(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.open)
            .into_iter()
            .filter(|call| call.tool != "checklist")
            .map(|call| {
                json!({
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": call.id,
                    "status": "failed",
                    "content": [text_content("stopped before it finished")],
                })
            })
            .collect()
    }

    fn settle(&mut self, tool: &str, status: &str, text: &str) -> Option<Value> {
        let at = self.open.iter().position(|call| call.tool == tool)?;
        let call = self.open.remove(at);
        let kept = match status {
            "completed" => StepStatus::Completed,
            _ => StepStatus::Failed,
        };
        self.kept.settled(&call.id, kept, call.rejected);
        let mut update = json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": call.id,
            "status": status,
            "content": [text_content(text)],
        });
        if call.rejected {
            update["_meta"] = json!({"saya": {"rejected": true}});
        }
        Some(update)
    }

    /// The diff a file change states, or a note saying why there is none.
    fn diff_content(&mut self, tool: &str, arguments: &Value) -> Option<Value> {
        if kind_of(tool) != "edit" {
            return None;
        }
        let path = arguments.get("path").and_then(Value::as_str)?;
        let diff = diff_of(path, arguments)?;
        if self.diffs >= MAX_DIFFS {
            return Some(text_content(&format!(
                "diff omitted: more than {MAX_DIFFS} changes in this turn"
            )));
        }
        Some(match diff {
            Ok(diff) => {
                self.diffs += 1;
                diff
            }
            Err(omitted) => text_content(&omitted),
        })
    }
}

/// The protocol diff of the change `arguments` state to `path`, or the line
/// saying it is too large to show. `None` for a call that states no change.
pub(super) fn diff_of(path: &str, arguments: &Value) -> Option<Result<Value, String>> {
    let (before, after) = change_diff::sides(arguments)?;
    if before.len() + after.len() > MAX_TEXT {
        return Some(Err(format!(
            "diff omitted: {path} changes {} bytes, too large to show",
            before.len().max(after.len())
        )));
    }
    // A whole-file write or an append has no before text to state.
    let old = (arguments.get("content").is_none() && !before.is_empty())
        .then(|| saya_types::redact(&before));
    Some(Ok(json!({
        "type": "diff",
        "path": saya_types::redact(path),
        "oldText": old,
        "newText": saya_types::redact(&after),
    })))
}

/// What the host's UI is told about an `insert_into_editor` call: the editor's
/// real answer (the tool's own notes), not the tool's generic completion line.
fn editor_outcome(summary: &str, output: Option<&str>) -> (&'static str, String) {
    let said = output.filter(|text| !text.is_empty()).unwrap_or(summary);
    if is_failure_summary(summary) {
        return ("failed", said.to_owned());
    }
    if said.contains(crate::plugins::editor::APPLIED_NOTE) {
        ("completed", "inserted into the editor".to_owned())
    } else if said.contains(crate::plugins::editor::DECLINED_NOTE) {
        (
            "failed",
            "the editor declined to insert the text".to_owned(),
        )
    } else {
        ("failed", said.to_owned())
    }
}

pub(super) fn text_content(text: &str) -> Value {
    json!({ "type": "content", "content": { "type": "text", "text": bounded(text) } })
}

/// `text`, redacted and cut to the update bound, marked when it was cut.
fn bounded(text: &str) -> String {
    let mut end = text.len().min(SCAN_LIMIT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = saya_types::redact(&text[..end]);
    let cut = end < text.len() || out.len() > MAX_TEXT;
    if out.len() > MAX_TEXT {
        let mut at = MAX_TEXT;
        while !out.is_char_boundary(at) {
            at -= 1;
        }
        out.truncate(at);
    }
    if cut {
        out.push_str("\n... [truncated]");
    }
    out
}

/// `value` with every string leaf redacted.
pub(super) fn redact_leaves(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(saya_types::redact(text)),
        Value::Array(items) => Value::Array(items.iter().map(redact_leaves).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), redact_leaves(item)))
                .collect(),
        ),
        other => other.clone(),
    }
}
