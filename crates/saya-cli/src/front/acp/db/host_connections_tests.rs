//! Host-provided connections, end to end: a session over a connection the
//! host passes runs read-only queries through the real tool path, the safety
//! layer holds, and no secret the host passes reaches anything persisted, any
//! frame, or the model.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::test_client::{Perm, run};
use super::support::{count_users, fresh, open, say, seed_sqlite, session_id, settings, updates};
use crate::commands::coding::parent_turn_provider::Reply;

const SENTINEL: &str = "SENTINEL-secret-7c1f";

fn studio(path: &Path) -> Value {
    json!([{"name": "studio", "kind": "sqlite", "path": path}])
}

fn query(sql: &str) -> Reply {
    Reply::Call {
        name: "bounded_sql_query",
        arguments: json!({"connection": "studio", "sql": sql}),
    }
}

/// The settling update of the first tool call, as `(status, text)`.
fn settled(notes: &[Value]) -> (String, String) {
    let update = updates(notes)
        .into_iter()
        .find(|u| u["sessionUpdate"] == "tool_call_update" && u["status"] != "in_progress")
        .unwrap_or_else(|| panic!("no settling update: {notes:?}"));
    (
        update["status"].as_str().unwrap().to_owned(),
        update["content"][0]["content"]["text"]
            .as_str()
            .unwrap_or("")
            .to_owned(),
    )
}

#[tokio::test]
async fn initialize_advertises_host_connections() {
    let rig = Rig::new(&fresh("hc-caps"), vec![]);
    let (_, answer) = run(settings(&rig, true), async |client| {
        client.initialize().await
    })
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["hostConnections"];
    assert_eq!(caps["maxConnections"], 16, "{answer}");
    assert_eq!(
        caps["kinds"],
        json!([
            "postgresql",
            "mysql",
            "sqlite",
            "snowflake",
            "clickhouse",
            "bigquery"
        ])
    );
}

#[tokio::test]
async fn a_host_connection_runs_a_read_query_through_the_tool_path() {
    let rig = Rig::new(
        &fresh("hc-read"),
        vec![
            query("SELECT name FROM users ORDER BY id"),
            Reply::Text("done"),
        ],
    );
    let db = rig.root.join("studio.sqlite3");
    seed_sqlite(&db, 2).await;
    let (_, (notes, bodies)) = run(settings(&rig, true), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = session_id(&open(client, &rig, json!({}), Some(studio(&db))).await);
        client
            .call(
                "session/prompt",
                say(&id, "query the database for the user names"),
            )
            .await;
        (client.notes.clone(), rig.provider.bodies())
    })
    .await;
    let (status, text) = settled(&notes);
    assert_eq!(status, "completed", "{text}");
    assert!(
        bodies[1].contains("ada") && bodies[1].contains("grace"),
        "the model read the rows"
    );
}

#[tokio::test]
async fn a_write_through_a_host_connection_is_refused_by_the_safety_layer() {
    let rig = Rig::new(
        &fresh("hc-write"),
        vec![query("DELETE FROM users"), Reply::Text("done")],
    );
    let db = rig.root.join("studio.sqlite3");
    seed_sqlite(&db, 2).await;
    let (_, notes) = run(settings(&rig, true), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = session_id(&open(client, &rig, json!({}), Some(studio(&db))).await);
        client
            .call(
                "session/prompt",
                say(&id, "query the database and delete the users"),
            )
            .await;
        client.notes.clone()
    })
    .await;
    let (status, text) = settled(&notes);
    assert_eq!(status, "failed", "{text}");
    assert!(text.contains("read-only"), "{text}");
    assert_eq!(count_users(&db).await, 2, "nothing was deleted");
}

#[tokio::test]
async fn a_write_mode_cannot_be_asked_for_by_the_host() {
    let rig = Rig::new(&fresh("hc-rw"), vec![]);
    let db = rig.root.join("studio.sqlite3");
    let (_, answer) = run(settings(&rig, true), async |client| {
        let bad = json!([{"name": "studio", "kind": "sqlite", "path": db, "read_only": false}]);
        open(client, &rig, json!({}), Some(bad)).await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32602, "{answer}");
    assert!(
        answer["error"]["message"]
            .as_str()
            .unwrap()
            .contains("read_only")
    );
}

#[tokio::test]
async fn malformed_connections_refuse_the_session_with_invalid_params() {
    let rig = Rig::new(&fresh("hc-bad"), vec![]);
    let (_, answer) = run(settings(&rig, true), async |client| {
        let bad = json!([{"name": "x", "kind": "mysql", "host": "h", "database": "d",
            "user": "u", "port": SENTINEL}]);
        open(client, &rig, json!({}), Some(bad)).await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32602, "{answer}");
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("port") && !message.contains(SENTINEL),
        "{message}"
    );
}

fn files_under(root: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_under(&path, found);
        } else {
            found.push(path);
        }
    }
}

#[tokio::test]
async fn an_inline_secret_reaches_no_file_frame_or_request() {
    let rig = Rig::new(
        &fresh("hc-secret"),
        vec![Reply::Text("hello"), Reply::Text("again")],
    );
    // Port 1 refuses at once: the session opens without the database, which
    // is the point; the secret was held and dropped without being shown.
    let wire = json!([{"name": "warehouse", "kind": "postgresql", "host": "127.0.0.1",
        "port": 1, "database": "d", "user": "u", "password": SENTINEL}]);
    let (_, (frames, bodies)) = run(settings(&rig, true), async |client| {
        let id = session_id(&open(client, &rig, json!({}), Some(wire)).await);
        client
            .call(
                "session/prompt",
                say(&id, "tell me about the warehouse database"),
            )
            .await;
        client
            .call("session/prompt", say(&id, "and the warehouse password?"))
            .await;
        (
            Value::Array(client.log.clone()).to_string(),
            rig.provider.bodies(),
        )
    })
    .await;
    // The request frame carries the secret by design: it is the one thing sent.
    let echoed = frames.matches(SENTINEL).count();
    assert_eq!(echoed, 1, "only the host's own request carries it");
    for body in &bodies {
        assert!(!body.contains(SENTINEL), "a provider request carried it");
    }
    let mut files = Vec::new();
    files_under(&rig.root, &mut files);
    assert!(
        files.len() > 2,
        "the session persisted something: {files:?}"
    );
    for file in files {
        let bytes = std::fs::read(&file).unwrap_or_default();
        let hit = bytes
            .windows(SENTINEL.len())
            .any(|w| w == SENTINEL.as_bytes());
        assert!(!hit, "{} holds the secret", file.display());
    }
}
