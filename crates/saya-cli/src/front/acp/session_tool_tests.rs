//! Tool reporting end to end: a scripted model calls tools, and the editor
//! sees them as protocol updates on the way to the answer.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn prompted(client: &mut Client, rig: &Rig) -> (Value, Vec<Value>) {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
    let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
    let answer = client.call("session/prompt", params).await;
    let updates = client
        .notes
        .iter()
        .map(|note| note["params"]["update"].clone())
        .collect();
    (answer, updates)
}

fn of_kind<'a>(updates: &'a [Value], tag: &str) -> Vec<&'a Value> {
    updates
        .iter()
        .filter(|u| u["sessionUpdate"] == tag)
        .collect()
}

#[tokio::test]
async fn a_tool_the_model_calls_is_reported_before_the_answer() {
    let rig = Rig::new(
        "tool-read",
        vec![
            Reply::Call {
                name: "read",
                arguments: json!({"path": "missing.txt"}),
            },
            Reply::Text("all done"),
        ],
    );
    let (_, (answer, updates)) = run(rig.settings("coding"), async |client| {
        prompted(client, &rig).await
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    let calls = of_kind(&updates, "tool_call");
    let settled = of_kind(&updates, "tool_call_update");
    assert_eq!(calls.len(), 1, "{updates:?}");
    assert_eq!(settled.len(), 1, "{updates:?}");
    assert_eq!(calls[0]["kind"], "read");
    assert!(calls[0]["title"].as_str().unwrap().contains("missing.txt"));
    assert_eq!(settled[0]["toolCallId"], calls[0]["toolCallId"]);
    // A usage update may follow the last round, and the session's title the
    // answer; the answer is the last content.
    let last = updates
        .iter()
        .rev()
        .find(|update| {
            !matches!(
                update["sessionUpdate"].as_str(),
                Some("usage_update" | "session_info_update")
            )
        })
        .unwrap();
    assert_eq!(last["sessionUpdate"], "agent_message_chunk");
    assert_eq!(last["content"]["text"], "all done");
}

#[tokio::test]
async fn a_write_nobody_can_approve_is_reported_failed_and_changes_nothing() {
    let rig = Rig::new(
        "tool-write",
        vec![
            Reply::Write {
                path: "out.txt",
                content: "hello",
            },
            Reply::Text("could not write"),
        ],
    );
    let (_, (_, updates)) = run(rig.settings("coding"), async |client| {
        prompted(client, &rig).await
    })
    .await;
    let calls = of_kind(&updates, "tool_call");
    let settled = of_kind(&updates, "tool_call_update");
    assert_eq!(calls.len(), 1, "{updates:?}");
    assert_eq!(calls[0]["kind"], "edit");
    assert_eq!(calls[0]["content"][0]["type"], "diff");
    assert_eq!(settled.len(), 1, "{updates:?}");
    assert_eq!(settled[0]["status"], "failed");
    assert!(!rig.folder.join("out.txt").exists());
}
