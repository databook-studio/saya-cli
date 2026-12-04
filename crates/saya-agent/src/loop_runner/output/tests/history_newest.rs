//! The newest tool group is the turn the model has not seen yet: no stage of
//! the history policy may replace a result in it, and a sibling call in the
//! same group never supersedes another.

use super::super::history_stub::*;
use crate::{ChatMessage, ToolCall};
use serde_json::json;

const BUDGET: usize = 8_000;
const HARD: usize = 12_000;
const RESULT_BYTES: usize = 4_000;

fn call(id: &str, name: &str, arguments: serde_json::Value) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: name.into(),
        arguments,
    }
}

fn result(id: &str) -> ChatMessage {
    ChatMessage {
        role: "tool".into(),
        content: json!({"rows": "x".repeat(RESULT_BYTES)}).to_string(),
        tool_call_id: Some(id.into()),
        ..Default::default()
    }
}

/// One assistant turn issuing `calls`, followed by one result per call.
fn turn(calls: Vec<ToolCall>) -> Vec<ChatMessage> {
    let results = calls
        .iter()
        .map(|call| result(&call.id))
        .collect::<Vec<_>>();
    let mut messages = vec![ChatMessage {
        role: "assistant".into(),
        content: String::new(),
        tool_calls: calls,
        ..Default::default()
    }];
    messages.extend(results);
    messages
}

fn base() -> Vec<ChatMessage> {
    vec![
        ChatMessage::text("system", "s"),
        ChatMessage::text("user", "ask"),
    ]
}

fn stubs(messages: &[ChatMessage]) -> usize {
    messages
        .iter()
        .filter(|message| message.content.starts_with(STUB_SENTINEL))
        .count()
}

#[test]
fn identical_calls_in_the_newest_turn_are_all_delivered_whole() {
    let sql = json!({"sql": "SELECT hex(randomblob(40000)) AS payload"});
    let mut messages = base();
    messages.extend(turn(
        (0..5)
            .map(|index| call(&format!("q{index}"), "bounded_sql_query", sql.clone()))
            .collect(),
    ));
    let snapshot = messages.clone();
    let mut state = HistoryStubState::default();
    let stubbed = stub_with_limits(&mut messages, 2, BUDGET, HARD, &mut state);
    assert_eq!(stubbed, 0, "the model has not seen these results yet");
    assert_eq!(
        messages, snapshot,
        "the newest turn is sent as the tools returned it"
    );
}

#[test]
fn a_sibling_in_the_same_turn_never_supersedes_an_older_group_member() {
    let sql = json!({"sql": "SELECT 1"});
    let mut messages = base();
    // An older turn with two identical calls, then a newer unrelated turn.
    messages.extend(turn(vec![
        call("a", "bounded_sql_query", sql.clone()),
        call("b", "bounded_sql_query", sql.clone()),
    ]));
    messages.extend(turn(vec![call(
        "c",
        "shell",
        json!({"command": "cargo test"}),
    )]));
    let mut state = HistoryStubState::default();
    stub_with_limits(&mut messages, 2, BUDGET, HARD * 10, &mut state);
    let first = &messages[3].content;
    assert!(
        !first.contains("superseded by"),
        "a call issued in the same turn does not supersede its sibling: {first}"
    );
}

#[test]
fn a_hard_ceiling_pass_leaves_the_newest_turn_whole() {
    let mut messages = base();
    messages.extend(turn(vec![call("r0", "read", json!({"path": "src/a.rs"}))]));
    messages.extend(turn(vec![
        call("r1", "read", json!({"path": "src/b.rs"})),
        call("r2", "read", json!({"path": "src/c.rs"})),
    ]));
    let mut state = HistoryStubState::default();
    stub_with_limits(&mut messages, 2, BUDGET, BUDGET, &mut state);
    let newest = &messages[messages.len() - 2..];
    assert_eq!(stubs(newest), 0, "the newest turn's reads stay whole");
}
