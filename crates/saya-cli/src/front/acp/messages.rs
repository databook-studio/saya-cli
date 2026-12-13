//! Message ids: how a host names a point in a session's conversation.
//!
//! A turn (a question and its answer) is the unit, so one id names both
//! messages of it: `msg-<n>`, `n` counting the session's recorded turns from
//! one. An id is stable for the life of the record: a later turn never
//! renumbers an earlier one. A prompt that was answered states the id of the
//! turn it recorded in `_meta.saya.messageId`, and a loaded session's replayed
//! messages carry theirs.

use serde_json::{Value, json};

const PREFIX: &str = "msg-";

/// The id of the `n`th recorded turn (counting from one).
pub(super) fn id_of(n: usize) -> String {
    format!("{PREFIX}{n}")
}

/// The turn an id names, counting from one, or why it names none of the
/// `turns` this session holds.
pub(super) fn parse(id: &Value, turns: usize) -> Result<usize, String> {
    let Some(text) = id.as_str() else {
        return Err("messageId must be a string".to_owned());
    };
    let n = text
        .strip_prefix(PREFIX)
        .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|digits| digits.parse::<usize>().ok());
    match n {
        Some(n) if (1..=turns).contains(&n) => Ok(n),
        _ => Err("messageId names no message of this session".to_owned()),
    }
}

/// `_meta` for an update or result that names message `n`.
pub(super) fn meta(n: usize) -> Value {
    json!({"saya": {"messageId": id_of(n)}})
}
