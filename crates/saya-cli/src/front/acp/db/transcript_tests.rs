//! Recorded transcripts of the database extensions, kept beside the others
//! under `tests/fixtures/acp/` and replayed the same way (see
//! `transcript_tests.rs`). Paths and timings are placeholders; no secret is in
//! them: the secret fields hold references.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::test_client::{Perm, run};
use super::super::transcript_tests::{check, normalised};
use super::support::{fresh, open, say, seed_sqlite, session_id, settings};
use crate::commands::coding::parent_turn_provider::Reply;

/// The transcript with the rig's own paths and the run's timings replaced.
fn stable(transcript: Value, root: &std::path::Path) -> Value {
    fn timings(value: &mut Value) {
        match value {
            Value::Object(map) => {
                for (key, item) in map.iter_mut() {
                    if key == "elapsedMs" {
                        *item = json!(0);
                    } else {
                        timings(item);
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(timings),
            _ => {}
        }
    }
    let text = transcript
        .to_string()
        .replace(&root.display().to_string(), "<root>");
    let mut value: Value = serde_json::from_str(&text).unwrap();
    timings(&mut value);
    value
}

fn connections(db: &std::path::Path) -> Value {
    json!([
        {"name": "studio", "kind": "sqlite", "path": db},
        {"name": "warehouse", "kind": "postgresql", "host": "127.0.0.1", "port": 1,
         "database": "sales", "user": "analyst", "sslmode": "require",
         "password": {"env": "STUDIO_WAREHOUSE_PASSWORD"}},
    ])
}

fn script() -> Vec<Reply> {
    vec![
        Reply::Call {
            name: "bounded_sql_query",
            arguments: json!({"connection": "studio", "sql": "SELECT id, name FROM users ORDER BY id"}),
        },
        Reply::Text("The users are ada and grace."),
    ]
}

#[tokio::test]
async fn host_connections_transcript_is_stable() {
    let rig = Rig::new(&fresh("tr-hc"), script());
    let db = rig.root.join("studio.sqlite3");
    seed_sqlite(&db, 2).await;
    let (_, transcript) = run(settings(&rig, true), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = session_id(&open(client, &rig, json!({}), Some(connections(&db))).await);
        client
            .call("session/prompt", say(&id, "list the users in the database"))
            .await;
        // A refusal names the field and never the value.
        let bad = json!([{"name": "x", "kind": "mysql", "host": "h", "database": "d",
            "user": "u", "port": "not-a-port"}]);
        let params =
            json!({"cwd": rig.folder, "mcpServers": [], "_meta": {"saya": {"connections": bad}}});
        client.call("session/new", params).await;
        normalised(client, &id, &rig.folder)
    })
    .await;
    check("e1_host_connections", &stable(transcript, &rig.root));
}

#[tokio::test]
async fn sql_events_transcript_is_stable() {
    let rig = Rig::new(&fresh("tr-sql"), script());
    let db = rig.root.join("studio.sqlite3");
    seed_sqlite(&db, 2).await;
    let (_, transcript) = run(settings(&rig, true), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let caps = json!({"_meta": {"saya": {"sqlEvents": true}}});
        let id = session_id(&open(client, &rig, caps, Some(connections(&db))).await);
        client
            .call("session/prompt", say(&id, "list the users in the database"))
            .await;
        normalised(client, &id, &rig.folder)
    })
    .await;
    check("e3_sql_events", &stable(transcript, &rig.root));
}
