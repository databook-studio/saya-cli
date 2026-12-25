//! The id of a request too long to read, from its first bytes, so its refusal
//! reaches the caller that is waiting for it.

use serde_json::Value;

/// How much of an over-long line is kept for this.
pub(super) const OVERSIZE_HEAD: usize = 1024;

/// The longest id, as written, that is echoed.
const MAX_ID_BYTES: usize = 128;

/// The id of the request `head` begins, read from its top-level members in
/// order. `None` when the start does not plainly show one: a response (it has
/// `result` or `error`), an id behind an object or array, or one cut short.
pub(super) fn request_id(head: &[u8]) -> Option<Value> {
    let mut rest = head.trim_ascii_start().strip_prefix(b"{")?;
    let mut id = None;
    loop {
        let Some((key, after)) = scalar(rest) else {
            return id;
        };
        let key: String = serde_json::from_slice(key).ok()?;
        let Some(after) = after.trim_ascii_start().strip_prefix(b":") else {
            return id;
        };
        if key == "result" || key == "error" {
            return None;
        }
        let Some((value, after)) = scalar(after) else {
            // An object, an array or a value cut short: nothing past it is
            // readable.
            return id;
        };
        if key == "id" {
            if value.len() > MAX_ID_BYTES {
                return None;
            }
            let value: Value = serde_json::from_slice(value).ok()?;
            id = (value.is_string() || value.is_number()).then_some(value);
        }
        match after.trim_ascii_start().strip_prefix(b",") {
            Some(next) => rest = next,
            None => return id,
        }
    }
}

/// The whole string, number or literal at the start of `text`, and what
/// follows it. A value that runs to the end of `text` may be cut, so it is
/// not one.
fn scalar(text: &[u8]) -> Option<(&[u8], &[u8])> {
    let text = text.trim_ascii_start();
    let end = match text.first()? {
        b'"' => {
            let mut at = 1;
            loop {
                match text.get(at)? {
                    b'\\' => at += 2,
                    b'"' => break at + 1,
                    _ => at += 1,
                }
            }
        }
        b'{' | b'[' => return None,
        _ => text
            .iter()
            .position(|byte| matches!(byte, b',' | b'}' | b' ' | b'\t' | b'\r'))?,
    };
    Some((&text[..end], &text[end..]))
}
