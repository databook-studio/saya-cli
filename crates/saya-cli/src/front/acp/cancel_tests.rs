//! `session/cancel`: mid-stream, mid-permission, and when nothing runs.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn prompt(session: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": "go"}]})
}

#[tokio::test]
async fn cancel_mid_stream_stops_the_turn_as_cancelled() {
    let rig = Rig::new("cancel-stream", vec![Reply::Text("never finished")]);
    rig.provider.hold_first();
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .send(json!({"jsonrpc":"2.0","id":70,"method":"session/prompt","params":prompt(&id)}))
            .await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        let answer = client.answer().await;
        rig.provider.release();
        answer
    })
    .await;
    assert_eq!(answer["id"], 70);
    assert_eq!(answer["result"]["stopReason"], "cancelled", "{answer}");
}

#[tokio::test]
async fn cancel_mid_permission_resolves_the_ask_and_cancels_the_turn() {
    let rig = Rig::new(
        "cancel-perm",
        vec![
            Reply::Write {
                path: "out.txt",
                content: "hello",
            },
            Reply::Text("done"),
        ],
    );
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Hold);
        let id = open(client, &rig).await;
        client
            .send(json!({"jsonrpc":"2.0","id":71,"method":"session/prompt","params":prompt(&id)}))
            .await;
        while client.asked.is_empty() {
            let frame = client.frame().await.expect("the server is there");
            if frame.get("method").is_some() && frame.get("id").is_some() {
                client.asked.push(frame);
            }
        }
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        client.answer().await
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "cancelled", "{answer}");
    assert!(!rig.folder.join("out.txt").exists());
}

#[tokio::test]
async fn a_cancel_with_nothing_running_is_ignored() {
    let rig = Rig::new("cancel-idle", vec![Reply::Text("fine")]);
    let (_, (answer, notes)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        client
            .notify("session/cancel", json!({"sessionId": "nope"}))
            .await;
        let answer = client.call("session/prompt", prompt(&id)).await;
        (answer, client.notes.len())
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    assert!(notes >= 1, "the answer still streamed");
}

/// Stop ends the command that is running, not only the turn around it, and the
/// command's step gets its final state.
#[cfg(unix)]
#[tokio::test]
async fn cancel_ends_the_command_that_is_running() {
    let rig = Rig::new(
        "cancel-command",
        vec![
            Reply::Call {
                name: "shell",
                arguments: json!({"command": "touch started && sleep 30"}),
            },
            Reply::Text("done"),
        ],
    );
    let started = rig.folder.join("started");
    let (_, (answer, took, notes)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = open(client, &rig).await;
        let turn = client.begin("session/prompt", prompt(&id)).await;
        while !started.exists() {
            tokio::select! {
                () = client.pump() => {}
                () = tokio::time::sleep(std::time::Duration::from_millis(20)) => {}
            }
        }
        let at = std::time::Instant::now();
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        let answer = client.answer().await;
        assert_eq!(answer["id"], turn);
        (answer, at.elapsed(), client.notes.clone())
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "cancelled", "{answer}");
    assert!(took < std::time::Duration::from_secs(15), "{took:?}");
    let last = (notes.iter())
        .rfind(|n| n["params"]["update"]["sessionUpdate"] == "tool_call_update")
        .unwrap_or_else(|| panic!("no step update: {notes:?}"));
    assert_eq!(last["params"]["update"]["status"], "failed", "{last}");
}
