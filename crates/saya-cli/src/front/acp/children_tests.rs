//! Child sessions: a helper the model starts is announced to the host, can be
//! loaded for reading, is marked in `session/list`, and ends with its parent.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

const ASK: &str = "use a helper to find where the tracked file is";

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn prompt(id: &str) -> Value {
    json!({"sessionId": id, "prompt": [{"type": "text", "text": ASK}]})
}

/// The root asks for one helper; the helper makes one call of its own.
fn script() -> Vec<Reply> {
    vec![
        Reply::Call {
            name: "helpers",
            arguments: json!({
                "description": "look around",
                "prompt": "find the tracked file in this folder",
                "subagent_type": "explore",
            }),
        },
        Reply::Call {
            name: "glob",
            arguments: json!({"pattern": "*"}),
        },
        Reply::Text("the helper found nothing tracked"),
        Reply::Text("root done"),
    ]
}

/// The `_saya/childSession` notifications held so far, in order.
fn announced(client: &Client) -> Vec<Value> {
    client
        .notes
        .iter()
        .filter(|note| note["method"] == "_saya/childSession")
        .map(|note| note["params"].clone())
        .collect()
}

#[tokio::test]
async fn a_helper_is_announced_running_then_done_with_its_report() {
    let rig = Rig::new("child-announce", script());
    let (_, (parent, seen)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id)).await;
        (id, announced(client))
    })
    .await;
    assert_eq!(seen.len(), 2, "{seen:?}");
    let child = seen[0]["childSessionId"].as_str().unwrap();
    assert_ne!(child, parent);
    for note in &seen {
        assert_eq!(note["sessionId"], parent.as_str());
        assert_eq!(note["parentSessionId"], parent.as_str());
        assert_eq!(note["childSessionId"], child);
        assert_eq!(note["title"], "look around");
    }
    assert_eq!(seen[0]["status"], "running");
    assert!(seen[0].get("summary").is_none());
    assert_eq!(seen[1]["status"], "done");
    assert!(
        seen[1]["summary"]
            .as_str()
            .unwrap()
            .contains("found nothing tracked"),
        "{seen:?}"
    );
}

#[tokio::test]
async fn a_child_loads_read_only_and_refuses_a_prompt() {
    let rig = Rig::new("child-load", script());
    let (_, (parent, child, loaded, replayed, refusals, after_close)) =
        run(rig.settings("coding"), async |client| {
            let id = open(client, &rig).await;
            client.call("session/prompt", prompt(&id)).await;
            let child = announced(client)[0]["childSessionId"]
                .as_str()
                .unwrap()
                .to_owned();
            let before = client.notes.len();
            let loaded = client
                .call(
                    "session/load",
                    json!({"sessionId": child, "cwd": rig.folder, "mcpServers": []}),
                )
                .await;
            let replayed: Vec<Value> = client.notes[before..]
                .iter()
                .filter(|note| note["params"]["sessionId"] == child.as_str())
                .map(|note| note["params"]["update"].clone())
                .collect();
            let say = json!({"sessionId": child, "prompt": [{"type": "text", "text": "hi"}]});
            let refusals = vec![
                client.call("session/prompt", say.clone()).await,
                client
                    .call(
                        "session/set_mode",
                        json!({"sessionId": child, "modeId": "ask"}),
                    )
                    .await,
            ];
            let closed = client
                .call("session/close", json!({"sessionId": child}))
                .await;
            let after_close = client.call("session/prompt", say).await;
            assert!(closed["result"].is_object(), "{closed}");
            (id, child, loaded, replayed, refusals, after_close)
        })
        .await;
    let meta = &loaded["result"]["_meta"]["saya"];
    assert_eq!(meta["readOnly"], true, "{loaded}");
    assert_eq!(meta["parentSessionId"], parent.as_str(), "{loaded}");
    let tags: Vec<&str> = replayed
        .iter()
        .map(|update| update["sessionUpdate"].as_str().unwrap())
        .collect();
    assert_eq!(
        tags,
        ["user_message_chunk", "agent_message_chunk"],
        "{replayed:?}"
    );
    assert_eq!(
        replayed[0]["content"]["text"],
        "find the tracked file in this folder"
    );
    assert!(
        replayed[1]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("found nothing tracked")
    );
    for refusal in &refusals {
        assert_eq!(refusal["error"]["code"], -32602, "{refusal}");
        let words = refusal["error"]["message"].as_str().unwrap();
        assert!(
            words.contains("read-only") && words.contains(&parent),
            "{words}"
        );
    }
    assert_eq!(after_close["error"]["code"], -32002, "{after_close}");
    assert_ne!(child, parent);
}

#[tokio::test]
async fn the_listing_marks_children_with_their_parent() {
    let rig = Rig::new("child-list", script());
    let (_, (parent, child, rows)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id)).await;
        let child = announced(client)[0]["childSessionId"]
            .as_str()
            .unwrap()
            .to_owned();
        let listed = client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        (
            id,
            child,
            listed["result"]["sessions"].as_array().unwrap().clone(),
        )
    })
    .await;
    let find = |id: &str| rows.iter().find(|row| row["sessionId"] == id).cloned();
    let child_row = find(&child).unwrap_or_else(|| panic!("the child is listed: {rows:?}"));
    assert_eq!(
        child_row["_meta"]["saya"]["parentSessionId"],
        parent.as_str()
    );
    assert_eq!(child_row["title"], "find the tracked file in this folder");
    assert_eq!(child_row["_meta"]["saya"]["description"], "look around");
    assert_eq!(child_row["_meta"]["saya"]["status"], "done");
    let parent_row = find(&parent).unwrap_or_else(|| panic!("the parent is listed: {rows:?}"));
    assert!(parent_row.get("_meta").is_none(), "{parent_row}");
}

#[tokio::test]
async fn cancelling_the_parent_cancels_its_running_child() {
    let rig = Rig::new("child-cancel", script());
    // The helper's own request is the second one: hold it, so the helper is
    // still working when the host cancels.
    rig.provider.hold_request(1);
    let (_, (ended, seen)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let turn = client.begin("session/prompt", prompt(&id)).await;
        while announced_len(client) == 0 {
            client.pump().await;
        }
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        let ended = client.finish(turn).await;
        rig.provider.release();
        (ended, announced(client))
    })
    .await;
    assert_eq!(ended["result"]["stopReason"], "cancelled", "{ended}");
    let statuses: Vec<&str> = seen
        .iter()
        .map(|note| note["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["running", "cancelled"], "{seen:?}");
}

/// The status `session/list` gives the helper's session.
async fn listed_status(client: &mut Client, rig: &Rig, child: &Value) -> Value {
    let list = client
        .call("session/list", json!({"cwd": rig.folder}))
        .await;
    let rows = list["result"]["sessions"].as_array().unwrap().clone();
    let row = rows.iter().find(|row| row["sessionId"] == *child).unwrap();
    row["_meta"]["saya"]["status"].clone()
}

#[tokio::test]
async fn a_helper_reads_as_running_only_while_its_engine_does() {
    let rig = Rig::new("child-crash", script());
    rig.provider.hold_request(1);
    let (_, (child, left)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let turn = client.begin("session/prompt", prompt(&id)).await;
        while announced_len(client) == 0 {
            client.pump().await;
        }
        let child = announced(client)[0]["childSessionId"].clone();
        assert_eq!(listed_status(client, &rig, &child).await, "running");
        // What an engine that ends here leaves behind.
        let dir = rig.settings("coding").session_dir;
        let file = dir.join(format!("{}.json", child.as_str().unwrap()));
        let left = (file.clone(), std::fs::read(&file).unwrap());
        rig.provider.release();
        client.finish(turn).await;
        assert_eq!(listed_status(client, &rig, &child).await, "done");
        (child, left)
    })
    .await;
    std::fs::write(left.0, left.1).unwrap();
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        assert_eq!(listed_status(client, &rig, &child).await, "failed");
    })
    .await;
}

fn announced_len(client: &Client) -> usize {
    announced(client).len()
}

#[tokio::test]
async fn a_helper_that_cannot_start_is_announced_failed() {
    let rig = Rig::new(
        "child-fail",
        vec![
            Reply::Call {
                name: "helpers",
                arguments: json!({
                    "description": "bad type",
                    "prompt": "do it",
                    "subagent_type": "no-such-type",
                }),
            },
            Reply::Text("root done"),
        ],
    );
    let (_, seen) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id)).await;
        announced(client)
    })
    .await;
    let statuses: Vec<&str> = seen
        .iter()
        .map(|note| note["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["running", "failed"], "{seen:?}");
}

#[tokio::test]
async fn the_capability_is_advertised() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["childSessions"];
    assert_eq!(caps["maxChildren"], 64, "{answer}");
}

#[path = "team_tests.rs"]
mod team_tests;
