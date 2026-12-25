//! A turn a guard stops is worded for a client, not a terminal, and calls that
//! each do something are not a stop.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

/// One prompt over `replies`: the answer and everything the agent said.
async fn prompted(label: &str, replies: Vec<Reply>) -> (Value, String) {
    let rig = Rig::new(label, replies);
    for n in 0..12 {
        std::fs::write(rig.folder.join(format!("f{n}.txt")), "x\n").unwrap();
    }
    let (_, out) = run(rig.settings("coding"), async |client: &mut Client| {
        client
            .policy
            .extend((0..12).map(|_| Perm::Select("allow_once")));
        client.initialize().await;
        let opened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
        let answer = client.call("session/prompt", prompt).await;
        let said = (client.notes.iter())
            .filter(|n| n["params"]["update"]["sessionUpdate"] == "agent_message_chunk")
            .filter_map(|n| n["params"]["update"]["content"]["text"].as_str())
            .collect::<String>();
        (answer, said)
    })
    .await;
    out
}

fn read(path: &str) -> Reply {
    Reply::Call {
        name: "read",
        arguments: json!({ "path": path }),
    }
}

#[tokio::test]
async fn a_stopped_turn_names_no_command_and_states_its_reason() {
    let mut replies: Vec<Reply> = (0..8).map(|_| read("f0.txt")).collect();
    replies.push(Reply::Text("stopping here"));
    let (answer, said) = prompted("stop-repeat", replies).await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    assert_eq!(
        answer["result"]["_meta"]["saya"]["stopped"]["reason"], "repeating",
        "{answer}"
    );
    assert!(said.contains("Stopped: one call kept giving"), "{said}");
    assert!(
        !said.contains("saya job") && !said.contains("limits."),
        "{said}"
    );
}

#[tokio::test]
async fn a_reopened_paused_chat_states_the_same_reason() {
    let mut replies: Vec<Reply> = (0..8).map(|_| read("f0.txt")).collect();
    replies.push(Reply::Text("stopping here"));
    let rig = Rig::new("stop-replay", replies);
    std::fs::write(rig.folder.join("f0.txt"), "x\n").unwrap();
    let opening = json!({"cwd": rig.folder, "mcpServers": []});
    let (_, id) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await;
        let opened = client.call("session/new", opening.clone()).await;
        let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
        client.call("session/prompt", prompt).await;
        client.call("session/close", json!({"sessionId": id})).await;
        id
    })
    .await;
    let (_, replayed) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await;
        let load = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []});
        client.call("session/load", load).await;
        client.notes.clone()
    })
    .await;
    let ended = (replayed.iter())
        .map(|n| &n["params"]["update"]["_meta"]["saya"])
        .find(|saya| saya["ended"].is_object())
        .unwrap_or_else(|| panic!("no ending: {replayed:?}"));
    assert_eq!(ended["stopped"]["reason"], "repeating", "{ended}");
    let reason = ended["ended"]["reason"].as_str().unwrap();
    assert!(
        reason.starts_with("Stopped: one call kept giving"),
        "{reason}"
    );
}

#[tokio::test]
async fn mode_and_command_words_are_for_a_client() {
    let rig = Rig::new("mode-words", vec![]);
    let (_, (said, notes)) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await;
        let opened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        let mut said = Vec::new();
        for line in ["/mode plan", "/mode", "/mode ask"] {
            let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": line}]});
            let before = client.notes.len();
            client.call("session/prompt", prompt).await;
            let words: String = (client.notes[before..].iter())
                .filter(|n| n["params"]["update"]["sessionUpdate"] == "agent_message_chunk")
                .filter_map(|n| n["params"]["update"]["content"]["text"].as_str())
                .collect();
            said.push(words);
        }
        (said, client.notes.clone())
    })
    .await;
    assert_eq!(said, ["Mode: plan.", "Mode: plan.", "Mode: ask."]);
    let commands = (notes.iter())
        .find(|n| n["params"]["update"]["sessionUpdate"] == "available_commands_update")
        .unwrap();
    assert!(
        !commands.to_string().contains("--new-session"),
        "{commands}"
    );
}

#[test]
fn parts_that_name_a_command_or_a_key_are_left_out() {
    use super::client_words::without_commands;
    assert_eq!(
        without_commands("job failed (x); inspect `saya job events <job>`"),
        "job failed (x)"
    );
    assert_eq!(
        without_commands(
            "stopped: no progress; resume with `saya job resume <job>` or raise limits.job.no_progress_turns"
        ),
        "stopped: no progress"
    );
    assert_eq!(
        without_commands("raise limits.job.max_cost_usd"),
        "stopped at a limit"
    );
    assert_eq!(without_commands("the model refused"), "the model refused");
}
