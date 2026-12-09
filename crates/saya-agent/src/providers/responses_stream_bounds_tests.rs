//! Bounds on a Responses stream: bytes, text, frames and tool calls.

use super::*;

#[test]
fn the_stream_byte_bound_holds() {
    let mut state = State::default();
    let chunk = vec![b'x'; MAX_STREAM_BYTES / 2 + 1];
    assert!(state.push(&chunk).is_ok());
    assert!(state.push(&chunk).is_err());
}

#[test]
fn accumulated_text_is_bounded_across_frames() {
    let delta = "x".repeat(60 * 1024);
    let one = frame(
        serde_json::json!({"type":"response.output_text.delta","output_index":0,"delta":delta}),
    );
    let mut state = State::default();
    let mut failed = false;
    for _ in 0..(MAX_STREAM_BYTES / delta.len() + 2) {
        if state.push(one.as_bytes()).is_err() {
            failed = true;
            break;
        }
        state.pending.clear();
    }
    assert!(failed, "text beyond the response budget is refused");
}

#[test]
fn the_frame_count_is_bounded_even_for_ignored_events() {
    let ping = frame(serde_json::json!({"type":"response.in_progress"}));
    let mut state = State::default();
    let mut failed = false;
    for _ in 0..=crate::MAX_STREAM_EVENTS {
        if state.push(ping.as_bytes()).is_err() {
            failed = true;
            break;
        }
    }
    assert!(failed);
}

#[test]
fn the_tool_call_count_is_bounded() {
    let mut state = State::default();
    let mut failed = false;
    for index in 0..=crate::MAX_TOOL_CALLS_PER_RESPONSE {
        let added = frame(
            serde_json::json!({"type":"response.output_item.added","output_index":index,
            "item":{"type":"function_call","call_id":format!("c{index}"),"name":"t"}}),
        );
        if state.push(added.as_bytes()).is_err() {
            failed = true;
            break;
        }
    }
    assert!(failed);
}
