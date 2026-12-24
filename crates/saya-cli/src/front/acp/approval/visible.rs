//! A request is drawn by the client, so no character in it may hide or reorder
//! the rest. Only what is shown is cleaned: the call runs as it was sent, and
//! the request says when the two differ.

use serde_json::{Value, json};

use crate::agent::tools::shell_policy::sanitise_prompt_text;
use crate::chat::Question;

const NOTE: &str = "This request holds control or invisible characters. Each is shown as \
                    \u{FFFD} below; what runs is unchanged from what was sent.";

/// `text` with those characters replaced. A Windows line ending stays one.
fn drawn(text: &str) -> String {
    text.split("\r\n")
        .map(sanitise_prompt_text)
        .collect::<Vec<_>>()
        .join("\r\n")
}

/// Every string of `value`, keys included, as it may be drawn.
pub(in crate::front::acp) fn cleaned(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(drawn(text)),
        Value::Array(items) => Value::Array(items.iter().map(cleaned).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (drawn(key), cleaned(item)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The note, when anything the request is built from had to be cleaned.
pub(super) fn note(call: &Value, question: &Question) -> Option<Value> {
    // The facts arrive already cleaned, so the call is what tells.
    let changed = cleaned(call) != *call || question.change.iter().any(|row| drawn(row) != *row);
    changed.then(|| json!({"type": "content", "content": {"type": "text", "text": NOTE}}))
}
