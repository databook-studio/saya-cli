//! Recorded transcripts of the core protocol: initialize, a new session, a
//! streamed prompt, approvals, cancel, config options, list/close/load and
//! the plan. They are kept beside the extension transcripts under
//! `tests/fixtures/acp/` for a host's own CI to replay; see the README there.
//! `SAYA_RECORD_ACP=1` rewrites a fixture after a reviewed protocol change.

use serde_json::{Value, json};

use super::fixture::{MODEL, Rig};
use super::test_client::{Client, Perm, run};
use super::transcript_tests::{
    Keep, check, normalised, normalised_keeping, without_database_capabilities,
};
use crate::commands::coding::parent_turn_provider::Reply;

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize_with(json!({})).await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    // The commands update follows the answer on its own task: wait for it, so
    // it sits at the same place in every transcript.
    client.notes_until(1).await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

/// The recorded frames with the time a session was last active (which is the
/// clock's) replaced, and the build-specific capabilities removed.
fn stable(transcript: Value) -> Value {
    let mut transcript = without_database_capabilities(transcript);
    for entry in transcript.as_array_mut().into_iter().flatten() {
        let Some(sessions) = entry["frame"].pointer_mut("/result/sessions") else {
            continue;
        };
        for session in sessions.as_array_mut().into_iter().flatten() {
            session["updatedAt"] = json!("<time>");
        }
    }
    transcript
}

#[tokio::test]
async fn initialize_and_new_transcript_is_stable() {
    let rig = Rig::new("tr-c1", vec![]);
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let keep = Keep {
            details: true,
            ..Keep::default()
        };
        normalised_keeping(client, &id, &rig.folder, keep)
    })
    .await;
    check("c1_initialize_and_new", &stable(transcript));
}

#[tokio::test]
async fn prompt_streaming_transcript_is_stable() {
    let rig = Rig::new(
        "tr-c2",
        vec![Reply::Chunks(&[
            "The orders ",
            "table holds ",
            "one row each.",
        ])],
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .call("session/prompt", prompt(&id, "what is orders?"))
            .await;
        let keep = Keep {
            usage: true,
            ..Keep::default()
        };
        normalised_keeping(client, &id, &rig.folder, keep)
    })
    .await;
    check("c2_prompt_streaming", &stable(transcript));
}

fn write_script() -> Vec<Reply> {
    vec![
        Reply::Write {
            path: "out.txt",
            content: "hello",
        },
        Reply::Text("done"),
    ]
}

async fn permission_run(label: &str, choice: &'static str) -> Value {
    let rig = Rig::new(label, write_script());
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select(choice));
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id, "write it")).await;
        normalised(client, &id, &rig.folder)
    })
    .await;
    stable(transcript)
}

#[tokio::test]
async fn permission_allow_transcript_is_stable() {
    let transcript = permission_run("tr-c3", "allow_once").await;
    check("c3_tool_call_permission_allow", &transcript);
}

#[tokio::test]
async fn permission_reject_transcript_is_stable() {
    let transcript = permission_run("tr-c4", "reject_once").await;
    check("c4_tool_call_permission_reject", &transcript);
}

#[tokio::test]
async fn cancel_transcript_is_stable() {
    let rig = Rig::new("tr-c5", vec![Reply::Text("never finished")]);
    rig.provider.hold_first();
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let request = json!({"jsonrpc": "2.0", "id": 70, "method": "session/prompt",
            "params": prompt(&id, "go")});
        client.send(request).await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        client.answer().await;
        rig.provider.release();
        normalised(client, &id, &rig.folder)
    })
    .await;
    check("c5_cancel", &stable(transcript));
}

#[tokio::test]
async fn config_options_transcript_is_stable() {
    let rig = Rig::new("tr-c6", vec![]);
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let mode = json!({"sessionId": id, "configId": "mode", "value": "read-only"});
        client.call("session/set_config_option", mode).await;
        client.notes_until(3).await;
        let model = json!({"sessionId": id, "configId": "model", "value": CATALOGUE_MODEL});
        client.call("session/set_config_option", model).await;
        client.notes_until(4).await;
        let unknown = json!({"sessionId": id, "configId": "thought_level", "value": "high"});
        client.call("session/set_config_option", unknown).await;
        let keep = Keep {
            choices: true,
            ..Keep::default()
        };
        normalised_keeping(client, &id, &rig.folder, keep)
    })
    .await;
    assert_ne!(CATALOGUE_MODEL, MODEL);
    check("c6_config_options", &stable(transcript));
}

/// A model the catalogue offers for the scripted provider, other than its own.
const CATALOGUE_MODEL: &str = "gpt-4o";

#[tokio::test]
async fn list_close_load_transcript_is_stable() {
    let rig = Rig::new("tr-c7", vec![Reply::Text("It sums orders.")]);
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .call("session/prompt", prompt(&id, "remember me"))
            .await;
        client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        client.call("session/close", json!({"sessionId": id})).await;
        let load = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []});
        client.call("session/load", load).await;
        normalised(client, &id, &rig.folder)
    })
    .await;
    check("c7_list_load_close", &stable(transcript));
}

#[tokio::test]
async fn plan_transcript_is_stable() {
    let tasks = json!({"tasks": [
        {"title": "read the parser", "status": "done"},
        {"title": "fix the bug", "status": "in_progress"},
        {"title": "add a test", "status": "pending"},
    ]});
    let rig = Rig::new(
        "tr-c8",
        vec![
            Reply::Call {
                name: "checklist",
                arguments: tasks,
            },
            Reply::Text("planned"),
        ],
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id, "plan it")).await;
        normalised(client, &id, &rig.folder)
    })
    .await;
    check("c8_plan", &stable(transcript));
}
