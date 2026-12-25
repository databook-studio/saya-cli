//! A command that did not succeed is shown as failed, with how it ended; a
//! search that found nothing is a result.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

/// The settling update of one allowed shell call, and the request that follows.
async fn settled(label: &str, arguments: Value) -> (Value, String) {
    let rig = Rig::new(
        label,
        vec![
            Reply::Call {
                name: "shell",
                arguments,
            },
            Reply::Text("done"),
        ],
    );
    std::fs::write(rig.folder.join("a.txt"), "one\n").unwrap();
    let (_, update) = run(rig.settings("coding"), async |client: &mut Client| {
        client.policy.push_back(Perm::Select("allow_once"));
        client.initialize().await;
        let opened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "run it"}]});
        client.call("session/prompt", prompt).await;
        (client.notes.iter())
            .map(|note| note["params"]["update"].clone())
            .find(|u| u["sessionUpdate"] == "tool_call_update" && u["content"].is_array())
            .expect("the call settled")
    })
    .await;
    (update, rig.provider.bodies()[1].clone())
}

fn said(update: &Value) -> &str {
    update["content"][0]["content"]["text"]
        .as_str()
        .unwrap_or("")
}

/// Says a word and ends with 2, as each system's shell separates commands.
const EXIT_TWO: &str = if cfg!(windows) {
    "echo nope& exit 2"
} else {
    "echo nope; exit 2"
};

#[tokio::test]
async fn a_non_zero_exit_is_failed_and_says_the_code() {
    let (update, next) = settled("exit-2", json!({"command": EXIT_TWO})).await;
    assert_eq!(update["status"], "failed", "{update}");
    assert!(said(&update).contains("nope"), "{update}");
    assert!(said(&update).contains("exit code 2"), "{update}");
    assert!(
        !next.contains("exit code 2"),
        "the model's text is unchanged: {next}"
    );
}

#[tokio::test]
async fn a_search_that_found_nothing_is_a_result() {
    let (update, _) = settled("grep-none", json!({"command": "grep zebra a.txt"})).await;
    assert_eq!(update["status"], "completed", "{update}");
    assert!(said(&update).contains("exit code 1"), "{update}");
}

#[tokio::test]
async fn a_search_that_could_not_run_is_failed() {
    let (update, _) = settled("grep-bad", json!({"command": "grep zebra missing.txt"})).await;
    assert_eq!(update["status"], "failed", "{update}");
}

#[tokio::test]
async fn a_success_says_nothing_about_its_exit() {
    let (update, _) = settled("exit-0", json!({"command": "echo fine"})).await;
    assert_eq!(update["status"], "completed", "{update}");
    assert!(!said(&update).contains("exit code"), "{update}");
}
