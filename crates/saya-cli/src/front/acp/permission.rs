//! A call put to the editor as `session/request_permission`, and the editor's
//! answer read back as the engine's.
//!
//! Only three answers exist here: once, for the session, and no. A saved
//! project rule is never offered and never produced, so a peer cannot write
//! persistent configuration, and anything that is not a clear yes is a no.

use serde_json::{Value, json};

use super::approval;
use crate::agent::tools::consent::Answer;
use crate::chat::Question;

const ALLOW_ONCE: &str = "allow_once";
const ALLOW_SESSION: &str = "allow_always";
const REJECT: &str = "reject_once";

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
/// `tool` is empty for a call that is not one the session reported: a
/// worker's.
pub(super) fn request(session: &str, call_id: &str, tool: &str, question: &Question) -> Value {
    let shown = approval::shown(tool, question);
    // First, and as plain content, so a host that knows nothing of it shows it.
    let reason = question.why.map(|why| {
        json!({"type": "content", "content": {"type": "text", "text": crate::chat::because(why)}})
    });
    let mut call = json!({
        "toolCallId": call_id,
        "title": shown.title,
        "kind": shown.kind,
        "status": "pending",
        "content": reason
            .into_iter()
            .chain(shown.note)
            .chain([shown.content])
            .collect::<Vec<_>>(),
    });
    if let Some(raw) = shown.raw_input {
        call["rawInput"] = raw;
    }
    let mut params = json!({
        "sessionId": session,
        "toolCall": call,
        "options": options(question.grant.is_some()),
    });
    if let Some(mcp) = approval::mcp(question) {
        params["_meta"]["saya"]["mcp"] = mcp;
    }
    params
}

/// The answer to a request, `None` when it failed. A failed or cancelled one
/// is not the person's own.
pub(super) fn settled(reply: Option<Value>, grant_offered: bool) -> Answer {
    if !reply.as_ref().is_some_and(chosen) {
        saya_agent::nobody_answered();
    }
    reply.map_or(Answer::Deny, |reply| answer_of(&reply, grant_offered))
}

/// Whether the reply says a person picked an option.
pub(super) fn chosen(reply: &Value) -> bool {
    reply["outcome"]["outcome"] == "selected"
}

/// The engine's answer to the editor's reply. Never [`Answer::Always`].
pub(super) fn answer_of(reply: &Value, grant_offered: bool) -> Answer {
    let outcome = &reply["outcome"];
    if !chosen(reply) {
        return Answer::Deny;
    }
    match outcome["optionId"].as_str() {
        Some(ALLOW_ONCE) => Answer::Once,
        Some(ALLOW_SESSION) if grant_offered => Answer::Session,
        _ => Answer::Deny,
    }
}
