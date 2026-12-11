//! What a host's connections replace and what they leave alone: the user's
//! saved profiles are not reachable from a host-driven session, a session with
//! no `_meta` is exactly what it was, and `session/load` takes the connections
//! again.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::test_client::{Perm, run};
use super::support::{
    assert_same_text, fresh, open, say, seed_sqlite, session_id, settings, updates,
};
use crate::commands::coding::parent_turn_provider::Reply;

/// A user's `connections.toml` with one saved profile, `saved`.
fn save_profile(rig: &Rig) {
    let toml = "[profiles.saved]\ntype = \"sqlite\"\npath = \"/nonexistent/saved.sqlite3\"\n";
    std::fs::write(rig.root.join("config/connections.toml"), toml).unwrap();
}

fn listed(notes: &[Value]) -> String {
    updates(notes)
        .iter()
        .filter(|u| u["sessionUpdate"] == "agent_message_chunk")
        .filter_map(|u| u["content"]["text"].as_str())
        .collect()
}

async fn connections_line(host: Option<Value>) -> String {
    let rig = Rig::new(&fresh("hs-list"), vec![]);
    save_profile(&rig);
    let db = rig.root.join("studio.sqlite3");
    seed_sqlite(&db, 1).await;
    let host = host.map(|_| json!([{"name": "studio", "kind": "sqlite", "path": db}]));
    let (_, notes) = run(settings(&rig, true), async |client| {
        let id = session_id(&open(client, &rig, json!({}), host).await);
        client
            .call("session/prompt", say(&id, "/connections"))
            .await;
        client.notes.clone()
    })
    .await;
    listed(&notes)
}

#[tokio::test]
async fn the_hosts_connections_replace_the_users_saved_ones() {
    let without = connections_line(None).await;
    assert!(
        without.contains("saved"),
        "the user's profile is there: {without}"
    );
    let with = connections_line(Some(json!(true))).await;
    assert!(with.contains("studio"), "{with}");
    assert!(
        !with.contains("saved"),
        "the saved profile is not reachable: {with}"
    );
}

#[tokio::test]
async fn a_session_without_the_key_is_what_it_was() {
    let mut bodies = Vec::new();
    for meta in [
        None,
        Some(json!({"saya": {}})),
        Some(json!({"other": {"connections": []}})),
    ] {
        let rig = Rig::new(&fresh("hs-same"), vec![Reply::Text("hello")]);
        let (_, body) = run(settings(&rig, true), async |client| {
            client.initialize().await;
            let mut params = json!({"cwd": rig.folder, "mcpServers": []});
            if let Some(meta) = meta.clone() {
                params["_meta"] = meta;
            }
            let id = session_id(&client.call("session/new", params).await);
            client.call("session/prompt", say(&id, "hello")).await;
            rig.provider.bodies()[0]
                .replace(&id, "<session>")
                .replace(&rig.root.display().to_string(), "<root>")
        })
        .await;
        bodies.push(body);
    }
    assert_same_text(&bodies[0], &bodies[1], "an empty saya meta");
    assert_same_text(&bodies[0], &bodies[2], "another vendor's meta");
}

#[tokio::test]
async fn session_load_takes_the_connections_again() {
    let rig = Rig::new(
        &fresh("hs-load"),
        vec![
            Reply::Text("hello"),
            Reply::Call {
                name: "bounded_sql_query",
                arguments: json!({"connection": "studio", "sql": "SELECT name FROM users"}),
            },
            Reply::Text("done"),
        ],
    );
    let db = rig.root.join("studio.sqlite3");
    seed_sqlite(&db, 2).await;
    let wire = || json!([{"name": "studio", "kind": "sqlite", "path": db}]);
    let (_, bodies) = run(settings(&rig, true), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = session_id(&open(client, &rig, json!({}), Some(wire())).await);
        client.call("session/prompt", say(&id, "hello")).await;
        client.call("session/close", json!({"sessionId": id})).await;
        let params = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": [],
            "_meta": {"saya": {"connections": wire()}}});
        let loaded = client.call("session/load", params).await;
        assert!(loaded.get("error").is_none(), "{loaded}");
        client
            .call("session/prompt", say(&id, "query the database for names"))
            .await;
        rig.provider.bodies()
    })
    .await;
    assert!(
        bodies.last().unwrap().contains("grace"),
        "the loaded session queried the host's database"
    );
}
