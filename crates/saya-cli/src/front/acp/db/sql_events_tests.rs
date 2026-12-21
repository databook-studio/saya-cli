//! Structured SQL events, end to end: present only for a host that opted in,
//! one `running` then one last event per query, faithful rows, bounded and
//! marked when cut, and the model's own view of the call untouched.

use std::path::Path;

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::test_client::{Client, Perm, run};
use super::support::{
    assert_same_text, fresh, open, say, seed_sqlite, session_id, settings, sql_events,
};
use crate::commands::coding::parent_turn_provider::Reply;

pub(super) const FLAG: fn() -> Value = || json!({"_meta": {"saya": {"sqlEvents": true}}});

pub(super) fn studio(path: &Path) -> Value {
    json!([{"name": "studio", "kind": "sqlite", "path": path}])
}

pub(super) fn query(sql: &str) -> Vec<Reply> {
    vec![
        Reply::Call {
            name: "bounded_sql_query",
            arguments: json!({"connection": "studio", "sql": sql}),
        },
        Reply::Text("done"),
    ]
}

/// One scripted query through a host session: the notes, the provider's
/// request bodies and every frame the server wrote.
pub(super) struct Ran {
    pub(super) notes: Vec<Value>,
    pub(super) bodies: Vec<String>,
    pub(super) frames: String,
}

pub(super) async fn ran(label: &str, caps: Value, allow: bool, seed: usize, sql: &str) -> Ran {
    let rig = Rig::new(&fresh(label), query(sql));
    let db = rig.root.join("studio.sqlite3");
    seed_sqlite(&db, seed).await;
    ran_over(&rig, &db, caps, allow, sql).await
}

pub(super) async fn ran_over(rig: &Rig, db: &Path, caps: Value, allow: bool, _sql: &str) -> Ran {
    let (_, ran) = run(settings(rig, allow), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = session_id(&open(client, rig, caps, Some(studio(db))).await);
        client
            .call("session/prompt", say(&id, "query the database"))
            .await;
        let strip = |text: String| {
            let text = text.replace(&id, "<session>");
            super::super::scrub::path_in(&text, &rig.root, "<root>")
        };
        Ran {
            notes: client.notes.clone(),
            bodies: rig.provider.bodies().into_iter().map(strip).collect(),
            frames: strip(Value::Array(client.log.clone()).to_string()),
        }
    })
    .await;
    ran
}

#[tokio::test]
async fn initialize_advertises_sql_events_with_their_bounds() {
    let rig = Rig::new(&fresh("sq-caps"), vec![]);
    let (_, answer) = run(settings(&rig, true), async |client| {
        client.initialize().await
    })
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["sqlEvents"];
    assert_eq!(
        caps,
        &json!({"maxRows": 50, "maxBytes": 262144}),
        "{answer}"
    );
}

#[tokio::test]
async fn a_host_that_opted_in_sees_running_then_ok_with_typed_rows() {
    let sql = "SELECT id, name, note FROM users ORDER BY id";
    let seen = ran("sq-ok", FLAG(), true, 2, sql).await;
    let events = sql_events(&seen.notes);
    assert_eq!(events.len(), 2, "{events:?}");
    let (running, ok) = (&events[0], &events[1]);
    assert_eq!(running["status"], "running");
    assert_eq!(running["rows"], json!([]));
    assert_eq!(running["queryId"], ok["queryId"], "one query, one id");
    assert_eq!(ok["status"], "ok");
    assert_eq!(ok["connection"], "studio");
    assert_eq!(ok["sql"], sql);
    assert_eq!(
        ok["columns"],
        json!([{"name": "id", "type": "integer"}, {"name": "name", "type": "string"},
               {"name": "note", "type": "unknown"}])
    );
    assert_eq!(ok["rows"], json!([[0, "ada", null], [1, "grace", null]]));
    assert_eq!(ok["rowCount"], 2);
    assert_eq!(ok["truncated"], false);
    assert!(ok["elapsedMs"].is_u64());
    assert!(ok.get("error").is_none());
}

#[tokio::test]
async fn without_the_flag_no_frame_carries_sql_and_the_model_sees_the_same() {
    let sql = "SELECT id, name FROM users ORDER BY id";
    let plain = ran("sq-plain", json!({}), true, 2, sql).await;
    let off = ran(
        "sq-off",
        json!({"_meta": {"saya": {"sqlEvents": "true"}}}),
        true,
        2,
        sql,
    )
    .await;
    let on = ran("sq-on", FLAG(), true, 2, sql).await;
    assert!(sql_events(&plain.notes).is_empty());
    assert!(!plain.frames.contains("\"_meta\":{\"saya\":{\"sql\""));
    assert_eq!(off.bodies.len(), plain.bodies.len());
    assert_eq!(
        agent_frames(&off.frames),
        agent_frames(&plain.frames),
        "frames are identical"
    );
    assert_eq!(on.bodies.len(), plain.bodies.len());
    for (on, plain) in on.bodies.iter().zip(&plain.bodies) {
        assert_same_text(on, plain, "the model's requests do not change");
    }
}

/// What the server wrote after `initialize`, without the usage figures that
/// follow the provider's accounting: the frames a host that opted out sees.
fn agent_frames(frames: &str) -> Vec<Value> {
    let frames: Vec<Value> = serde_json::from_str(frames).unwrap();
    frames
        .into_iter()
        .filter(|entry| entry["dir"] == "agent")
        .skip(1)
        .filter(|entry| entry["frame"]["params"]["update"]["sessionUpdate"] != "usage_update")
        .collect()
}

#[tokio::test]
async fn a_failing_query_is_an_error_event_with_a_redacted_reason() {
    let seen = ran("sq-err", FLAG(), true, 2, "SELECT * FROM nowhere").await;
    let last = sql_events(&seen.notes).pop().unwrap();
    assert_eq!(last["status"], "error", "{last}");
    assert_eq!(last["rows"], json!([]));
    assert!(
        last["error"].as_str().unwrap().contains("nowhere"),
        "{last}"
    );
}

#[tokio::test]
async fn a_write_is_a_refused_event() {
    let seen = ran("sq-ref", FLAG(), true, 2, "DELETE FROM users").await;
    let last = sql_events(&seen.notes).pop().unwrap();
    assert_eq!(last["status"], "refused", "{last}");
    assert!(
        last["error"].as_str().unwrap().contains("read-only"),
        "{last}"
    );
    assert_eq!(last["sql"], "DELETE FROM users");
}

#[tokio::test]
async fn a_cancelled_query_is_a_cancelled_event() {
    let slow = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 400000000) \
                SELECT count(*) FROM c";
    let rig = Rig::new(&fresh("sq-cancel"), query(slow));
    let db = rig.root.join("studio.sqlite3");
    seed_sqlite(&db, 1).await;
    let (_, notes) = run(settings(&rig, true), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = session_id(&open(client, &rig, FLAG(), Some(studio(&db))).await);
        let prompt = json!({"jsonrpc": "2.0", "id": 90, "method": "session/prompt",
            "params": say(&id, "query the database")});
        client.send(prompt).await;
        until_running(client).await;
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        let answer = client.answer().await;
        assert_eq!(answer["result"]["stopReason"], "cancelled", "{answer}");
        client.notes.clone()
    })
    .await;
    let last = sql_events(&notes).pop().unwrap();
    assert_eq!(last["status"], "cancelled", "{last}");
}

async fn until_running(client: &mut Client) {
    loop {
        let frame = client.frame().await.expect("the server is there");
        if frame.get("method").is_some() && frame.get("id").is_some() {
            client.answer_server_request(&frame).await;
            continue;
        }
        let running =
            frame.pointer("/params/update/_meta/saya/sql/status") == Some(&json!("running"));
        client.notes.push(frame);
        if running {
            return;
        }
    }
}
