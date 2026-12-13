//! Recorded transcripts of the round-3 extensions: ask the user, plan
//! approval, effort, fork, rewind and memory items. Like the other transcripts
//! they are replayed against the engine, so a fixture cannot drift.

use saya_store::{ProjectPreferenceStore, SqliteStateStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Ask, Client, Perm, run};
use super::transcript_tests::{Keep, check, normalised_keeping, without_database_capabilities};
use crate::commands::coding::parent_turn_provider::Reply;

async fn open(client: &mut Client, rig: &Rig, capabilities: Value) -> String {
    client.initialize_with(capabilities).await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn say(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

fn keep() -> Keep {
    Keep {
        extensions: true,
        choices: true,
        ..Keep::default()
    }
}

/// The transcript with `others` (ids that are random per run) named by their
/// placeholders, and the capabilities every build shares.
fn recorded(client: &Client, session: &str, rig: &Rig, others: &[(&str, &str)]) -> Value {
    let mut text = normalised_keeping(client, session, &rig.folder, keep()).to_string();
    for (id, placeholder) in others {
        text = text.replace(id, placeholder);
    }
    without_database_capabilities(serde_json::from_str(&text).unwrap())
}

#[tokio::test]
async fn ask_user_transcript_is_stable() {
    let rig = Rig::new(
        "d1-ask",
        vec![
            Reply::Call {
                name: "ask_user",
                arguments: json!({
                    "question": "Which color?",
                    "options": [{"label": "Blue", "description": "calm"}, {"label": "Red"}]
                }),
            },
            Reply::Text("Blue it is."),
        ],
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.answers.push_back(Ask::Answer("Blue"));
        let id = open(client, &rig, json!({"_meta": {"saya": {"askUser": true}}})).await;
        client
            .call("session/prompt", say(&id, "pick a color"))
            .await;
        recorded(client, &id, &rig, &[])
    })
    .await;
    check("d1_ask_user", &transcript);
}

#[tokio::test]
async fn plan_approval_transcript_is_stable() {
    let rig = Rig::new("d1-plan", vec![Reply::Text("1. add the table\n2. migrate")]);
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("approve_plan"));
        let id = open(client, &rig, json!({})).await;
        client
            .call(
                "session/set_mode",
                json!({"sessionId": id, "modeId": "plan"}),
            )
            .await;
        client
            .call("session/prompt", say(&id, "plan the change"))
            .await;
        recorded(client, &id, &rig, &[])
    })
    .await;
    check("d1_plan_approval", &transcript);
}

#[tokio::test]
async fn effort_transcript_is_stable() {
    let rig = Rig::new("d1-effort", vec![]);
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, json!({})).await;
        for (option, value) in [("model", "gpt-5"), ("effort", "high")] {
            let params = json!({"sessionId": id, "configId": option, "value": value});
            client.call("session/set_config_option", params).await;
        }
        recorded(client, &id, &rig, &[])
    })
    .await;
    check("d1_effort", &transcript);
}

#[tokio::test]
async fn fork_transcript_is_stable() {
    let rig = Rig::new(
        "d1-fork",
        vec![Reply::Text("first answer"), Reply::Text("second answer")],
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, json!({})).await;
        client
            .call("session/prompt", say(&id, "question one"))
            .await;
        client
            .call("session/prompt", say(&id, "question two"))
            .await;
        let forked = client
            .call(
                "_saya/forkSession",
                json!({"sessionId": id, "messageId": "msg-1"}),
            )
            .await;
        let fork = forked["result"]["sessionId"].as_str().unwrap().to_owned();
        recorded(client, &id, &rig, &[(&fork, "<fork>")])
    })
    .await;
    check("d1_fork", &transcript);
}

#[tokio::test]
async fn rewind_transcript_is_stable() {
    let rig = Rig::new(
        "d1-rewind",
        vec![
            Reply::Write {
                path: "out.txt",
                content: "one",
            },
            Reply::Text("wrote one"),
            Reply::Write {
                path: "out.txt",
                content: "two",
            },
            Reply::Text("wrote two"),
        ],
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        client.policy.push_back(Perm::Select("allow_once"));
        let id = open(client, &rig, json!({})).await;
        client.call("session/prompt", say(&id, "make it one")).await;
        client.call("session/prompt", say(&id, "make it two")).await;
        for (scope, dry) in [("files", true), ("both", false)] {
            let params = json!({
                "sessionId": id, "messageId": "msg-1", "scope": scope, "dryRun": dry
            });
            client.call("_saya/rewind", params).await;
        }
        recorded(client, &id, &rig, &[])
    })
    .await;
    check("d1_rewind", &transcript);
}

#[tokio::test]
async fn memory_transcript_is_stable() {
    let rig = Rig::new("d1-memory", vec![]);
    let store = SqliteStateStore::new(rig.root.join("state.sqlite3"));
    let worktree = crate::commands::preferences::worktree_id_for(&rig.folder).unwrap();
    let mut ids = Vec::new();
    for (index, text) in ["Prefer tabs.", "Run tests first."].iter().enumerate() {
        let added = store
            .add_project_preference(&worktree, text, 1_000 + index as i64)
            .await
            .unwrap();
        ids.push(added.id.as_str().to_owned());
    }
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, json!({})).await;
        client
            .call("_saya/sessionDetails", json!({"sessionId": id}))
            .await;
        client
            .call(
                "_saya/memory/forget",
                json!({"sessionId": id, "id": ids[0]}),
            )
            .await;
        client
            .call("_saya/sessionDetails", json!({"sessionId": id}))
            .await;
        recorded(
            client,
            &id,
            &rig,
            &[(&ids[0], "<pref-1>"), (&ids[1], "<pref-2>")],
        )
    })
    .await;
    check("d1_memory", &transcript);
}
