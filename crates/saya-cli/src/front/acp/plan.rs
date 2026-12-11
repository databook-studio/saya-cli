//! The plan and usage updates: what the session already holds, in the
//! protocol's words. Nothing here is estimated: a plan is the session's task
//! list as the model wrote it, and a usage update is the token count a
//! provider reported for its last request against the model's window.

use saya_types::{SessionTaskList, TaskStatus};
use serde_json::{Value, json};

/// The `plan` update for a task list. The task list has no priorities, so
/// every entry is `medium`, the schema's middle value.
pub(super) fn plan(list: &SessionTaskList) -> Value {
    let entries: Vec<Value> = list
        .tasks
        .iter()
        .map(|task| {
            let status = match task.status {
                TaskStatus::Pending => "pending",
                TaskStatus::InProgress => "in_progress",
                // A status added later reads as not started, the safe side.
                TaskStatus::Done => "completed",
                _ => "pending",
            };
            json!({"content": task.title, "priority": "medium", "status": status})
        })
        .collect();
    json!({"sessionUpdate": "plan", "entries": entries})
}

/// The `usage_update` for `used` tokens of a `size`-token window. No cost is
/// sent: the reported cost is not tracked per request here.
pub(super) fn usage(used: u64, size: u64) -> Value {
    json!({"sessionUpdate": "usage_update", "used": used, "size": size})
}
