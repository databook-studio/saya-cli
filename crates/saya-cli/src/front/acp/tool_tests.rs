use std::sync::Arc;

use saya_agent::{AgentEvent, AgentEventSink};
use serde_json::{Value, json};
use tokio::sync::mpsc::Receiver;

use super::front::AcpFront;
use super::server::Out;
use super::tool_kind::kind_of;
use super::updates::Chunks;

fn sink() -> (Arc<dyn AgentEventSink>, Receiver<String>) {
    let (out, queued) = Out::channel(256);
    let peer = Arc::new(super::peer::Peer::new(out.clone()));
    let front = AcpFront::new(
        Chunks::new(out, "s1"),
        false,
        peer,
        "s1",
        Default::default(),
    );
    (crate::chat::ChatFront::sink(&front), queued)
}

fn updates(queued: &mut Receiver<String>) -> Vec<Value> {
    let mut found = Vec::new();
    while let Ok(frame) = queued.try_recv() {
        let value: Value = serde_json::from_str(&frame).unwrap();
        found.push(value["params"]["update"].clone());
    }
    found
}

fn requested(name: &str, arguments: Value) -> AgentEvent {
    AgentEvent::ToolRequested {
        name: name.into(),
        arguments,
        effect: None,
        caller: None,
    }
}

fn completed(name: &str, summary: &str, output: Option<&str>) -> AgentEvent {
    AgentEvent::ToolCompleted {
        name: name.into(),
        summary: summary.into(),
        output: output.map(str::to_owned),
        caller: None,
    }
}

macro_rules! kind_row {
    ($test:ident, $kind:literal, $($tool:literal),+) => {
        #[test]
        fn $test() {
            for tool in [$($tool),+] {
                assert_eq!(kind_of(tool), $kind, "{tool}");
            }
        }
    };
}

kind_row!(
    reading_tools_are_read,
    "read",
    "read",
    "list",
    "glob",
    "skill"
);
kind_row!(searching_tools_are_search, "search", "grep", "mcp_search");
kind_row!(
    file_changing_tools_are_edit,
    "edit",
    "edit",
    "write",
    "notebook_edit"
);
kind_row!(delete_is_delete, "delete", "delete");
kind_row!(shell_is_execute, "execute", "shell");
kind_row!(network_tools_are_fetch, "fetch", "web_fetch", "web_search");
kind_row!(
    everything_else_is_other,
    "other",
    "bounded_sql_query",
    "schema_discovery",
    "helpers",
    "some_new_tool"
);

#[tokio::test]
async fn a_call_is_pending_when_requested_and_completed_when_it_returns() {
    let (sink, mut queued) = sink();
    sink.emit(requested("read", json!({"path": "src/main.rs"})))
        .await;
    sink.emit(completed("read", "read 1 file", Some("fn main() {}")))
        .await;
    let sent = updates(&mut queued);
    assert_eq!(sent.len(), 2, "{sent:?}");
    let (call, done) = (&sent[0], &sent[1]);
    assert_eq!(call["sessionUpdate"], "tool_call");
    assert_eq!(call["kind"], "read");
    assert_eq!(call["status"], "pending");
    assert!(call["title"].as_str().unwrap().contains("src/main.rs"));
    assert_eq!(call["locations"], json!([{"path": "src/main.rs"}]));
    assert_eq!(done["sessionUpdate"], "tool_call_update");
    assert_eq!(done["toolCallId"], call["toolCallId"]);
    assert_eq!(done["status"], "completed");
    assert_eq!(done["content"][0]["type"], "content");
    assert!(
        done["content"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("fn main")
    );
}

#[tokio::test]
async fn two_calls_of_one_tool_settle_oldest_first() {
    let (sink, mut queued) = sink();
    sink.emit(requested("read", json!({"path": "a"}))).await;
    sink.emit(requested("read", json!({"path": "b"}))).await;
    sink.emit(completed("read", "ok", None)).await;
    let sent = updates(&mut queued);
    assert_ne!(sent[0]["toolCallId"], sent[1]["toolCallId"]);
    assert_eq!(sent[2]["toolCallId"], sent[0]["toolCallId"]);
}

#[tokio::test]
async fn a_failed_call_is_reported_failed() {
    let (sink, mut queued) = sink();
    sink.emit(requested("shell", json!({"command": "false"})))
        .await;
    sink.emit(completed("shell", "shell failed: exit 1", None))
        .await;
    let sent = updates(&mut queued);
    assert_eq!(sent[1]["status"], "failed");
}

#[tokio::test]
async fn a_denied_call_is_failed_with_the_reason() {
    let (sink, mut queued) = sink();
    sink.emit(requested("shell", json!({"command": "rm -rf x"})))
        .await;
    sink.emit(AgentEvent::ToolDenied {
        name: "shell".into(),
        reason: "denied by permission rule".into(),
        caller: None,
        arguments: Value::Null,
    })
    .await;
    let sent = updates(&mut queued);
    assert_eq!(sent[1]["status"], "failed");
    assert!(
        sent[1]["content"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("denied by permission rule")
    );
}

#[tokio::test]
async fn an_edit_carries_its_diff() {
    let (sink, mut queued) = sink();
    let args = json!({"path": "a.txt", "old_string": "one", "new_string": "two"});
    sink.emit(requested("edit", args)).await;
    let sent = updates(&mut queued);
    assert_eq!(sent[0]["kind"], "edit");
    assert_eq!(
        sent[0]["content"][0],
        json!({"type": "diff", "path": "a.txt", "oldText": "one", "newText": "two"})
    );
}

#[tokio::test]
async fn a_whole_file_write_has_no_old_text() {
    let (sink, mut queued) = sink();
    sink.emit(requested(
        "write",
        json!({"path": "new.txt", "content": "hello"}),
    ))
    .await;
    let sent = updates(&mut queued);
    assert_eq!(
        sent[0]["content"][0],
        json!({"type": "diff", "path": "new.txt", "oldText": null, "newText": "hello"})
    );
}

#[tokio::test]
async fn secrets_never_cross_in_a_title_an_output_or_a_diff() {
    let (sink, mut queued) = sink();
    let secret = "sk-abcdef1234567890abcdef";
    let command = format!("curl -H 'Authorization: Bearer {secret}' https://example.test");
    sink.emit(requested("shell", json!({"command": command})))
        .await;
    sink.emit(completed(
        "shell",
        "ok",
        Some(&format!("Authorization: Bearer {secret}\n")),
    ))
    .await;
    sink.emit(requested(
        "write",
        json!({"path": ".env", "content": format!("x-api-key: {secret}\n")}),
    ))
    .await;
    let text = serde_json::to_string(&updates(&mut queued)).unwrap();
    assert!(!text.contains(secret), "{text}");
}

#[tokio::test]
async fn shell_and_sql_calls_carry_no_raw_input() {
    let (sink, mut queued) = sink();
    sink.emit(requested("shell", json!({"command": "ls"})))
        .await;
    sink.emit(requested(
        "bounded_sql_query",
        json!({"connection": "demo", "sql": "SELECT 1\nFROM t"}),
    ))
    .await;
    sink.emit(requested("read", json!({"path": "a"}))).await;
    let sent = updates(&mut queued);
    assert!(sent[0].get("rawInput").is_none());
    assert!(sent[1].get("rawInput").is_none());
    assert!(sent[2].get("rawInput").is_some());
    assert_eq!(sent[1]["kind"], "other");
    assert!(
        sent[1]["title"]
            .as_str()
            .unwrap()
            .contains("SELECT 1 FROM t")
    );
}

#[tokio::test]
async fn output_is_capped_and_marked_truncated() {
    let (sink, mut queued) = sink();
    sink.emit(requested("read", json!({"path": "big"}))).await;
    sink.emit(completed("read", "ok", Some(&"x".repeat(50_000))))
        .await;
    let sent = updates(&mut queued);
    let text = sent[1]["content"][0]["content"]["text"].as_str().unwrap();
    assert!(text.len() <= 8 * 1024 + 64, "{}", text.len());
    assert!(text.contains("truncated"));
}

#[tokio::test]
async fn a_turn_carries_at_most_twenty_diffs() {
    let (sink, mut queued) = sink();
    sink.emit(AgentEvent::TurnStarted).await;
    for n in 0..22 {
        let args = json!({"path": format!("f{n}"), "content": "x"});
        sink.emit(requested("write", args)).await;
    }
    let sent = updates(&mut queued);
    let with_diff = sent
        .iter()
        .filter(|u| u["content"][0]["type"] == "diff")
        .count();
    assert_eq!(with_diff, 20);
    assert_eq!(sent.len(), 22, "every call is still reported");
}

#[tokio::test]
async fn a_helpers_own_calls_are_not_reported() {
    let (sink, mut queued) = sink();
    sink.emit(AgentEvent::ToolRequested {
        name: "read".into(),
        arguments: json!({"path": "a"}),
        effect: None,
        caller: Some("helper-1".into()),
    })
    .await;
    assert!(updates(&mut queued).is_empty());
}
