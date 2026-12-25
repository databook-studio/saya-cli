//! `ask` over the wire: a sandboxed command that can change files is put to
//! the editor first. A host that proves no sandbox runs such a call on the
//! host, so there it is asked as any host call is.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::fs;

use saya_agent::ApprovalPolicy;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::agent::tools::shell_policy;
use crate::commands::coding::parent_turn_provider::Reply;

fn boxed(command: &str) -> Reply {
    Reply::Call {
        name: "shell",
        arguments: json!({"command": command, "sandbox": true}),
    }
}

/// Runs one prompt per scripted command in `mode`, answering the permission
/// requests in turn; returns the requests.
async fn drive(rig: &Rig, mode: &str, answers: &[&'static str], turns: usize) -> Vec<Value> {
    let (_, asked) = run(rig.settings("coding"), async |client: &mut Client| {
        client.policy = answers.iter().map(|id| Perm::Select(id)).collect();
        client.initialize().await;
        let opened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        let session = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        client
            .call(
                "session/set_mode",
                json!({"sessionId": session, "modeId": mode}),
            )
            .await;
        for _ in 0..turns {
            client
                .call(
                    "session/prompt",
                    json!({"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}),
                )
                .await;
        }
        client.asked.clone()
    })
    .await;
    asked
}

fn proves(rig: &Rig) -> bool {
    shell_policy::prove(&rig.folder, ApprovalPolicy::Ask).is_some()
}

fn rig(label: &str, commands: &[&str]) -> Rig {
    let script = commands
        .iter()
        .flat_map(|command| [boxed(command), Reply::Text("done")])
        .collect();
    Rig::new(label, script)
}

#[tokio::test]
async fn ask_asks_before_a_sandboxed_write_and_a_refusal_writes_nothing() {
    let rig = rig("sandbox-ask-reject", &["echo made > made.txt"]);
    let asked = drive(&rig, "ask", &["reject_once"], 1).await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    let request = &asked[0]["params"]["toolCall"];
    if proves(&rig) {
        assert_eq!(request["rawInput"]["sandbox"], true, "{request}");
        // A redirect also says why it is asked, ahead of the command.
        let why = request["content"][0]["content"]["text"].as_str().unwrap();
        assert_eq!(why, "Asking because it redirects to or from a file.");
        let text = request["content"][1]["content"]["text"].as_str().unwrap();
        assert!(
            text.contains("runs in the sandbox: can change files in this project, no network"),
            "{text}"
        );
    }
    assert!(!rig.folder.join("made.txt").exists());
}

#[tokio::test]
async fn allow_for_this_chat_runs_it_and_does_not_ask_again() {
    // One plain command: only those name a grant.
    let command = "mktemp made.XXXXXX";
    let rig = rig("sandbox-ask-session", &[command, command]);
    let asked = drive(&rig, "ask", &["allow_always"], 2).await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    let made = fs::read_dir(&rig.folder)
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().starts_with("made.")
        })
        .count();
    assert_eq!(made, 2, "both calls ran");
}

#[tokio::test]
async fn a_read_only_command_and_accept_edits_do_not_ask() {
    let read = rig("sandbox-ask-read", &["git status"]);
    let init = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&read.folder)
        .status()
        .expect("git runs");
    assert!(init.success());
    assert!(drive(&read, "ask", &[], 1).await.is_empty());
    let edits = rig("sandbox-ask-edits", &["echo made > made.txt"]);
    if proves(&edits) {
        assert!(drive(&edits, "accept-edits", &[], 1).await.is_empty());
        assert!(edits.folder.join("made.txt").exists());
    } else {
        // A host command asks under accept-edits, and a refusal writes nothing.
        let asked = drive(&edits, "accept-edits", &["reject_once"], 1).await;
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert!(!edits.folder.join("made.txt").exists());
    }
}
