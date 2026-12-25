//! What a call printed, cut for the operator's step detail.
//!
//! This is a second, smaller view of a tool result: the model reads the shaped
//! result in `tool_shape`, and this text never reaches a request. It is
//! redacted the way the model's copy is, then cut to [`MAX_UI_OUTPUT_LINES`]
//! lines and [`MAX_UI_OUTPUT_BYTES`] bytes, keeping the head and the tail
//! around a cut marker.

use saya_types::redact;
use serde_json::Value;

use super::tools::floor_boundary;

/// Most lines the step detail keeps of one call's output (marker excluded).
pub(super) const MAX_UI_OUTPUT_LINES: usize = 40;
/// Most bytes the step detail keeps of one call's output, marker included.
pub(super) const MAX_UI_OUTPUT_BYTES: usize = 4096;
const HEAD_LINES: usize = 28;
const TAIL_LINES: usize = MAX_UI_OUTPUT_LINES - HEAD_LINES;
/// Room kept for a cut marker, so the whole text still fits the byte bound.
const MARKER_ROOM: usize = 64;

/// The text a result printed: a command's stdout, then its stderr, or a result
/// that is plain text. `None` when it printed nothing.
pub fn ui_output(result: &Value) -> Option<String> {
    let text = match result {
        Value::String(text) => text.clone(),
        Value::Object(map) => {
            let field = |key: &str| map.get(key).and_then(Value::as_str).unwrap_or("");
            let (out, err) = (field("stdout"), field("stderr"));
            match (out.trim().is_empty(), err.trim().is_empty()) {
                (true, true) => String::new(),
                (false, true) => out.to_owned(),
                (true, false) => err.to_owned(),
                (false, false) => format!("{}\nstderr:\n{}", out.trim_end(), err),
            }
        }
        _ => String::new(),
    };
    let text = match ending(result) {
        Some(ending) => format!("{}\n{ending}", text.trim_end()),
        None => text,
    };
    let text = redact(text.trim());
    (!text.trim().is_empty()).then(|| bound(&text))
}

/// The line that says how a command ended, when it did not simply succeed.
fn ending(result: &Value) -> Option<String> {
    let running = result.get("status").and_then(Value::as_str) == Some("running");
    let ran_out = result.get("timed_out").and_then(Value::as_bool) == Some(true);
    match result.get("exit_code").and_then(Value::as_i64) {
        _ if running && ran_out => Some("still running in the background".to_owned()),
        Some(0) => None,
        Some(code) => Some(format!("exit code {code}")),
        None if ran_out => Some("timed out".to_owned()),
        None => None,
    }
}

/// Head and tail of `text` around a marker, within the line and byte bounds.
pub(super) fn bound(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let by_lines = if lines.len() > MAX_UI_OUTPUT_LINES {
        let cut = lines.len() - HEAD_LINES - TAIL_LINES;
        format!(
            "{}\n[... {cut} lines cut ...]\n{}",
            lines[..HEAD_LINES].join("\n"),
            lines[lines.len() - TAIL_LINES..].join("\n")
        )
    } else {
        text.to_owned()
    };
    if by_lines.len() <= MAX_UI_OUTPUT_BYTES {
        return by_lines;
    }
    let room = MAX_UI_OUTPUT_BYTES - MARKER_ROOM;
    let head_end = floor_boundary(&by_lines, room * 5 / 8);
    let mut tail_start = by_lines.len() - room * 3 / 8;
    while !by_lines.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    let cut = tail_start - head_end;
    format!(
        "{}\n[... {cut} bytes cut ...]\n{}",
        &by_lines[..head_end],
        &by_lines[tail_start..]
    )
}

#[cfg(test)]
#[path = "ui_output_tests.rs"]
mod tests;
