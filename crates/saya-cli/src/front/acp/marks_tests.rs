//! The marks a client reads instead of recognising text or names: which turn
//! is a review, and what a listed command needs.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

#[tokio::test]
async fn a_review_turn_is_marked_live_and_on_replay() {
    let rig = Rig::in_checkout("mark-review", vec![Reply::Text("nothing wrong")]);
    let init = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&rig.folder)
        .status()
        .expect("git runs");
    assert!(init.success());
    let (_, (answer, replayed, commands)) =
        run(rig.settings("coding"), async |client: &mut Client| {
            client.initialize().await;
            let params = json!({"cwd": rig.folder, "mcpServers": []});
            let opened = client.call("session/new", params).await;
            let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
            let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "/review"}]});
            let answer = client.call("session/prompt", prompt).await;
            client.call("session/close", json!({"sessionId": id})).await;
            client.notes.clear();
            let load = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []});
            client.call("session/load", load).await;
            // Answered after the announcement, so the announcement is in the notes.
            client
                .call("_saya/sessionDetails", json!({"sessionId": id}))
                .await;
            let updates: Vec<Value> = (client.notes.iter())
                .map(|note| note["params"]["update"].clone())
                .collect();
            let replayed = (updates.iter())
                .find(|u| u["sessionUpdate"] == "user_message_chunk")
                .cloned()
                .unwrap_or_default();
            let commands = (updates.iter())
                .find_map(|u| u["availableCommands"].as_array().cloned())
                .unwrap_or_default();
            (answer, replayed, commands)
        })
        .await;
    assert_eq!(
        answer["result"]["_meta"]["saya"]["kind"], "review",
        "{answer}"
    );
    assert_eq!(replayed["_meta"]["saya"]["kind"], "review", "{replayed}");
    let needs = |name: &str| {
        let entry = commands.iter().find(|c| c["name"] == name);
        entry.unwrap_or_else(|| panic!("{name}: {commands:?}"))["_meta"]["saya"]["needs"].clone()
    };
    for name in ["review", "commit", "pr"] {
        assert_eq!(needs(name), "git", "{name}");
    }
    assert_eq!(needs("init"), "folder");
    assert!(needs("help").is_null());
}

#[tokio::test]
async fn the_engine_says_that_an_approved_plan_is_carried_out() {
    let rig = Rig::new("mark-plan-cap", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await
    })
    .await;
    assert_eq!(
        answer["result"]["agentCapabilities"]["_meta"]["saya"]["planApproval"],
        serde_json::json!({"version": 1, "continues": true}),
    );
}
