//! The team tools' definitions: a few words each, because every request byte
//! is re-sent on every turn. Read-shaped, no approval: they reach no file and
//! no program, only the people and workers of the session.

use saya_agent::ToolDefinition;
use serde_json::json;

use crate::commands::coding::team::MAX_TEXT_BYTES;

pub(super) const STATUS: &str = "team_status";
pub(super) const SEND: &str = "team_send";
pub(super) const CONTROL: &str = "team_control";

fn text(to: &str) -> serde_json::Value {
    json!({
        "type": "object",
        "properties": {
            "to": {"type": "string", "description": to},
            "text": {"type": "string", "minLength": 1, "maxLength": MAX_TEXT_BYTES},
        },
        "required": ["to", "text"],
        "additionalProperties": false
    })
}

fn none() -> serde_json::Value {
    json!({"type": "object", "properties": {}, "additionalProperties": false})
}

/// The lead's three.
pub(super) fn lead() -> Vec<ToolDefinition> {
    vec![
        super::definition(
            STATUS,
            "The team: each worker's id, label, model, status, step, files and result, and the last 10 messages.",
            none(),
            false,
        ),
        super::definition(
            SEND,
            "Send a short message to one worker by id. It reads it at its next step; a finished worker cannot.",
            text("Worker id."),
            false,
        ),
        super::definition(
            CONTROL,
            "Pause, resume or cancel one worker by id.",
            json!({
                "type": "object",
                "properties": {
                    "worker": {"type": "string", "description": "Worker id."},
                    "action": {"type": "string", "enum": ["pause", "resume", "cancel"]},
                },
                "required": ["worker", "action"],
                "additionalProperties": false
            }),
            false,
        ),
    ]
}

/// A worker's two.
pub(super) fn worker() -> Vec<ToolDefinition> {
    vec![
        super::definition(
            STATUS,
            "The other workers: id, label, status and current step.",
            none(),
            false,
        ),
        super::definition(
            SEND,
            "Send a short message to the lead or to another worker. It reads it at its next step.",
            text("\"lead\" or a worker id."),
            false,
        ),
    ]
}
