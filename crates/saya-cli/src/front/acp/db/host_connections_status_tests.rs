//! How each host connection opened is part of the open's answer:
//! `_meta.saya.connections: [{name, status, error?}]`, in the order the host
//! sent them, with a failure's reason redacted and never carrying a secret.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::test_client::run;
use super::connections::{parse, status};
use super::support::{fresh, open, say, seed_sqlite, session_id, settings};

const SENTINEL: &str = "SENTINEL-secret-7c1f";

fn unreachable(name: &str) -> Value {
    json!({"name": name, "kind": "postgresql", "host": "127.0.0.1", "port": 1,
        "database": "d", "user": "u", "password": SENTINEL})
}

fn lite(name: &str, path: &std::path::Path) -> Value {
    json!({"name": name, "kind": "sqlite", "path": path})
}

/// The `session/new` answer over `connections`, and every frame the client saw.
async fn opened(label: &str, connections: Option<Value>) -> (Value, String) {
    let rig = Rig::new(&fresh(label), vec![]);
    seed_sqlite(&rig.root.join("a.sqlite3"), 1).await;
    seed_sqlite(&rig.root.join("b.sqlite3"), 1).await;
    let connections = connections.map(|c| fill(c, &rig.root));
    let (_, got) = run(settings(&rig, true), async |client| {
        let answer = open(client, &rig, json!({}), connections).await;
        (answer, Value::Array(client.log.clone()).to_string())
    })
    .await;
    got
}

/// Replaces the `<root>` placeholder in sqlite paths.
fn fill(mut value: Value, root: &std::path::Path) -> Value {
    for item in value.as_array_mut().into_iter().flatten() {
        if let Some(path) = item.get("path").and_then(Value::as_str) {
            item["path"] = json!(path.replace("<root>", &root.display().to_string()));
        }
    }
    value
}

fn reported(answer: &Value) -> Vec<Value> {
    answer["result"]["_meta"]["saya"]["connections"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

#[tokio::test]
async fn a_good_and_an_unreachable_connection_are_ready_and_failed() {
    let both = json!([
        lite("studio", std::path::Path::new("<root>/a.sqlite3")),
        unreachable("warehouse")
    ]);
    let (answer, frames) = opened("st-mixed", Some(both)).await;
    let got = reported(&answer);
    assert_eq!(got.len(), 2, "{answer}");
    assert_eq!(got[0], json!({"name": "studio", "status": "ready"}));
    assert_eq!(got[1]["name"], "warehouse");
    assert_eq!(got[1]["status"], "failed");
    let why = got[1]["error"].as_str().expect("a reason");
    assert!(
        !why.is_empty() && !why.contains('\n') && !why.contains(SENTINEL),
        "{why}"
    );
    assert_eq!(
        frames.matches(SENTINEL).count(),
        1,
        "only the host's own request carries it"
    );
}

#[tokio::test]
async fn a_failed_primary_leaves_the_rest_not_opened() {
    let both = json!([
        unreachable("warehouse"),
        lite("studio", std::path::Path::new("<root>/a.sqlite3"))
    ]);
    let (answer, _) = opened("st-primary", Some(both)).await;
    let got = reported(&answer);
    assert_eq!(got[0]["status"], "failed");
    assert_eq!(got[1]["name"], "studio");
    assert_eq!(got[1]["status"], "failed");
    assert!(
        got[1]["error"].as_str().unwrap().contains("primary"),
        "{got:?}"
    );
}

#[tokio::test]
async fn all_good_connections_are_all_ready_in_the_hosts_order() {
    let two = json!([
        lite("zeta", std::path::Path::new("<root>/b.sqlite3")),
        lite("alpha", std::path::Path::new("<root>/a.sqlite3"))
    ]);
    let (answer, _) = opened("st-good", Some(two)).await;
    assert_eq!(
        reported(&answer),
        [
            json!({"name": "zeta", "status": "ready"}),
            json!({"name": "alpha", "status": "ready"})
        ]
    );
}

#[tokio::test]
async fn without_the_key_the_answer_is_what_it_was() {
    let (answer, _) = opened("st-none", None).await;
    let keys: Vec<&String> = answer["result"].as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        ["_meta", "configOptions", "modes", "sessionId"],
        "{answer}"
    );
    // Every session states its folder access there, and nothing of connections.
    let saya = answer["result"]["_meta"]["saya"].as_object().unwrap();
    assert_eq!(saya.keys().collect::<Vec<_>>(), ["workspace"], "{answer}");
}

#[tokio::test]
async fn session_load_reports_them_too() {
    let rig = Rig::new(&fresh("st-load"), vec![saya_reply()]);
    seed_sqlite(&rig.root.join("a.sqlite3"), 1).await;
    let wire = || {
        json!([
            lite("studio", &rig.root.join("a.sqlite3")),
            unreachable("warehouse")
        ])
    };
    let (_, loaded) = run(settings(&rig, true), async |client| {
        let id = session_id(&open(client, &rig, json!({}), Some(wire())).await);
        client.call("session/prompt", say(&id, "hello")).await;
        client.call("session/close", json!({"sessionId": id})).await;
        let params = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": [],
            "_meta": {"saya": {"connections": wire()}}});
        client.call("session/load", params).await
    })
    .await;
    let got = reported(&loaded);
    assert_eq!(
        (got[0]["status"].clone(), got[1]["status"].clone()),
        (json!("ready"), json!("failed"))
    );
}

fn saya_reply() -> crate::commands::coding::parent_turn_provider::Reply {
    crate::commands::coding::parent_turn_provider::Reply::Text("hello")
}

#[test]
fn a_reason_that_quotes_an_inline_secret_is_scrubbed() {
    let one = json!({"_meta": {"saya": {"connections": [unreachable("w")]}}});
    let host = parse(&one).unwrap().unwrap();
    let said = format!("could not log in with {SENTINEL} to postgres://u:{SENTINEL}@h/d\nmore");
    let got = status(Some(&host), &[("w".into(), said)]).unwrap();
    let text = got.to_string();
    assert!(!text.contains(SENTINEL) && !text.contains("more"), "{text}");
    assert_eq!(got[0]["status"], "failed");
}
