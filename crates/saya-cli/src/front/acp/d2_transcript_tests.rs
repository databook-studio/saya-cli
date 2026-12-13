//! Recorded transcripts of the round-3 engine-state extensions: child
//! sessions, jobs, MCP servers and grants. Like the other transcripts they are
//! replayed against the engine, so a fixture cannot drift.

use saya_config::{SavedRule, SavedRulesStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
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

/// The transcript with `others` (ids that are random per run) named by their
/// placeholders, and the capabilities every build shares.
fn recorded(client: &Client, session: &str, rig: &Rig, others: &[(&str, &str)]) -> Value {
    let keep = Keep {
        extensions: true,
        choices: true,
        engine_state: true,
        ..Keep::default()
    };
    let mut text = normalised_keeping(client, session, &rig.folder, keep).to_string();
    for (id, placeholder) in others {
        text = text.replace(id, placeholder);
    }
    without_database_capabilities(serde_json::from_str(&text).unwrap())
}

#[tokio::test]
async fn grants_transcript_is_stable() {
    let rig = Rig::new(
        "d2-grants",
        vec![
            Reply::Call {
                name: "shell",
                arguments: json!({"command": "mkdir -p one"}),
            },
            Reply::Text("done"),
        ],
    );
    let rule = SavedRule {
        prefix: "cargo test".to_owned(),
        saved_at: "2026-12-04T10:00:00Z".to_owned(),
        session: "earlier".to_owned(),
    };
    let store: SavedRulesStore = crate::always_allow::store_in(&rig.root, &rig.folder);
    assert_eq!(store.save(rule), Ok(true));
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_always"));
        let id = open(client, &rig, json!({})).await;
        client
            .call("session/prompt", say(&id, "make a folder"))
            .await;
        let listed = client
            .call("_saya/grants/list", json!({"sessionId": id}))
            .await;
        for grant in listed["result"]["grants"].as_array().unwrap() {
            let params = json!({"sessionId": id, "id": grant["id"]});
            client.call("_saya/grants/remove", params).await;
        }
        client
            .call("_saya/grants/list", json!({"sessionId": id}))
            .await;
        recorded(client, &id, &rig, &[])
    })
    .await;
    check("d2_grants", &transcript);
}
