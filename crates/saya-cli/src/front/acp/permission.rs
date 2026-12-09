//! A call put to the editor as `session/request_permission`, and the editor's
//! answer read back as the engine's.
//!
//! Only three answers exist here: once, for the session, and no. A saved
//! project rule is never offered and never produced, so a peer cannot write
//! persistent configuration, and anything that is not a clear yes is a no.

use serde_json::{Value, json};

use super::tool_kind::kind_of;
use super::updates::one_line;
use crate::agent::tools::consent::Answer;
use crate::chat::Question;

const ALLOW_ONCE: &str = "allow_once";
const ALLOW_SESSION: &str = "allow_always";
const REJECT: &str = "reject_once";
/// The most diff rows carried on a permission request.
const MAX_ROWS: usize = 40;

/// The options offered: the session-wide yes only when the call has a grant.
pub(super) fn options(grant_offered: bool) -> Value {
    let mut options =
        vec![json!({"optionId": ALLOW_ONCE, "name": "Allow once", "kind": "allow_once"})];
    if grant_offered {
        options.push(json!({
            "optionId": ALLOW_SESSION,
            "name": "Allow for this session",
            "kind": "allow_always",
        }));
    }
    options.push(json!({"optionId": REJECT, "name": "Reject", "kind": "reject_once"}));
    Value::Array(options)
}

/// The request's params for `question`, about the call `call_id` of `tool`.
pub(super) fn request(session: &str, call_id: &str, tool: &str, question: &Question) -> Value {
    let facts = one_line(&question.facts);
    let title = if facts.is_empty() {
        one_line(&question.caller)
    } else {
        facts
    };
    let mut call = json!({
        "toolCallId": call_id,
        "title": title,
        "kind": kind_of(tool),
        "status": "pending",
    });
    if !question.change.is_empty() {
        let rows: Vec<&str> = question
            .change
            .iter()
            .map(String::as_str)
            .take(MAX_ROWS)
            .collect();
        let text = saya_types::redact(&rows.join("\n"));
        call["content"] = json!([{"type": "content", "content": {"type": "text", "text": text}}]);
    }
    json!({
        "sessionId": session,
        "toolCall": call,
        "options": options(question.grant.is_some()),
    })
}

/// The engine's answer to the editor's reply. Never [`Answer::Always`].
pub(super) fn answer_of(reply: &Value, grant_offered: bool) -> Answer {
    let outcome = &reply["outcome"];
    if outcome["outcome"] != "selected" {
        return Answer::Deny;
    }
    match outcome["optionId"].as_str() {
        Some(ALLOW_ONCE) => Answer::Once,
        Some(ALLOW_SESSION) if grant_offered => Answer::Session,
        _ => Answer::Deny,
    }
}
