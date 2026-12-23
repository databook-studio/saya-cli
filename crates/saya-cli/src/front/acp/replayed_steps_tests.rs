//! A reopened chat shows what each turn did: the steps the host saw are kept on
//! the record, without arguments, output or contents, and replayed by
//! `session/load`.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

fn script() -> Vec<Reply> {
    vec![
        Reply::Call {
            name: "read",
            arguments: json!({"path": "notes.txt"}),
        },
        Reply::Call {
            name: "write",
            arguments: json!({"path": "out.txt", "content": "PRIVATE-CONTENT\nsecond\n"}),
        },
        Reply::Call {
            name: "shell",
            arguments: json!({"command": "echo api_key=sk-live-0123456789abcdef > k.txt"}),
        },
        Reply::Call {
            name: "grep",
            arguments: json!({"pattern": "PRIVATE-PATTERN"}),
        },
        Reply::Text("done"),
    ]
}

async fn chat(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
    client.policy.push_back(Perm::Select("allow_once"));
    client.policy.push_back(Perm::Select("reject_once"));
    client.call("session/prompt", prompt(&id, "do it")).await;
    id
}

fn record_of(rig: &Rig, id: &str) -> String {
    std::fs::read_to_string(rig.root.join("sessions").join(format!("{id}.json"))).unwrap()
}

#[tokio::test]
async fn a_load_replays_each_turns_steps_between_its_texts() {
    let rig = Rig::new("steps", script());
    std::fs::write(rig.folder.join("notes.txt"), "SECRET-OUTPUT-LINE\n").unwrap();
    let (_, id) = run(rig.settings("coding"), async |client| {
        chat(client, &rig).await
    })
    .await;

    let saved = record_of(&rig, &id);
    for hidden in [
        "PRIVATE-CONTENT",
        "SECRET-OUTPUT-LINE",
        "PRIVATE-PATTERN",
        "sk-live-0123456789abcdef",
    ] {
        assert!(!saved.contains(hidden), "{hidden} was kept: {saved}");
    }

    let (_, updates) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        client
            .call(
                "session/load",
                json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []}),
            )
            .await;
        client
            .notes
            .iter()
            .map(|note| note["params"]["update"].clone())
            .collect::<Vec<_>>()
    })
    .await;
    let tags: Vec<&str> = updates
        .iter()
        .filter_map(|update| update["sessionUpdate"].as_str())
        .filter(|tag| *tag != "available_commands_update")
        .collect();
    assert_eq!(
        tags,
        [
            "user_message_chunk",
            "tool_call",
            "tool_call",
            "tool_call",
            "tool_call",
            "agent_message_chunk",
        ],
        "{updates:?}"
    );
    let calls: Vec<&Value> = updates
        .iter()
        .filter(|update| update["sessionUpdate"] == "tool_call")
        .collect();
    for call in &calls {
        assert_eq!(call["_meta"]["saya"]["replayed"], true, "{call}");
        assert_eq!(call["_meta"]["saya"]["messageId"], "msg-1", "{call}");
        assert!(call.get("rawInput").is_none(), "{call}");
        assert!(call.get("content").is_none(), "{call}");
    }
    assert_eq!(calls[0]["kind"], "read");
    assert_eq!(calls[0]["title"], "Read notes.txt");
    assert_eq!(calls[0]["status"], "completed");
    assert_eq!(calls[0]["locations"], json!([{"path": "notes.txt"}]));
    assert_eq!(calls[1]["kind"], "edit");
    assert_eq!(calls[1]["status"], "completed");
    assert_eq!(calls[1]["_meta"]["saya"]["linesAdded"], 2);
    assert_eq!(calls[1]["_meta"]["saya"]["linesRemoved"], 0);
    assert_eq!(calls[2]["kind"], "execute");
    assert_eq!(calls[2]["status"], "failed");
    let command = calls[2]["_meta"]["saya"]["command"].as_str().unwrap();
    assert!(command.starts_with("echo "), "{command}");
    assert_eq!(calls[3]["title"], "Search");
}

#[tokio::test]
async fn a_loaded_session_never_reuses_a_replayed_call_id() {
    let rig = Rig::new(
        "steps-ids",
        vec![
            Reply::Call {
                name: "read",
                arguments: json!({"path": "a.txt"}),
            },
            Reply::Text("one"),
            Reply::Call {
                name: "read",
                arguments: json!({"path": "b.txt"}),
            },
            Reply::Text("two"),
        ],
    );
    let (_, id) = run(rig.settings("coding"), async |client| {
        chat(client, &rig).await
    })
    .await;
    let (_, ids) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        client
            .call(
                "session/load",
                json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []}),
            )
            .await;
        client.call("session/prompt", prompt(&id, "more")).await;
        client
            .notes
            .iter()
            .map(|note| note["params"]["update"].clone())
            .filter(|update| update["sessionUpdate"] == "tool_call")
            .map(|update| update["toolCallId"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    })
    .await;
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert_ne!(ids[0], ids[1], "{ids:?}");
}
