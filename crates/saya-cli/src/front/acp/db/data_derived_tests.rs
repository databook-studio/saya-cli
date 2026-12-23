//! A turn that read database data is saved as data-derived, and with data
//! sharing off nothing of it reaches the provider again.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::server::Settings;
use super::super::test_client::{Client, Perm, run};
use super::sql_events_tests::studio;
use super::support::{fresh, say, seed_sqlite, session_id, settings};
use crate::commands::coding::parent_turn_provider::Reply;

const DERIVED: &str = "the-first-user-is-ada";
const PLAIN: &str = "plain-words-only";

fn script() -> Vec<Reply> {
    vec![
        Reply::Call {
            name: "bounded_sql_query",
            arguments: json!({"connection": "studio", "sql": "SELECT name FROM users"}),
        },
        Reply::Text(DERIVED),
        Reply::Text(PLAIN),
    ]
}

async fn create(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let db = rig.root.join("studio.sqlite3");
    let params = json!({"cwd": rig.folder, "mcpServers": [],
        "_meta": {"saya": {"connections": studio(&db)}}});
    session_id(&client.call("session/new", params).await)
}

/// One session with sharing on: a turn that queried, then one that did not.
async fn chat(rig: &Rig, settings: Settings) -> String {
    let (_, id) = run(settings, async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = create(client, rig).await;
        client
            .call("session/prompt", say(&id, "query the database"))
            .await;
        client.call("session/prompt", say(&id, "say hello")).await;
        id
    })
    .await;
    id
}

fn saved(rig: &Rig, id: &str) -> Value {
    let path = rig.root.join("sessions").join(format!("{id}.json"));
    serde_json::from_slice(&std::fs::read(path).expect("the record reads")).unwrap()
}

/// Loads `id` with sharing off and the host asking for titles, prompts once,
/// and answers every request body the provider then received.
async fn resumed_without_sharing(rig: &Rig, id: &str) -> Vec<String> {
    let before = rig.provider.bodies().len();
    run(settings(rig, false), async |client| {
        client
            .initialize_with(json!({"_meta": {"saya": {"generateTitles": true}}}))
            .await;
        let params = json!({"cwd": rig.folder, "sessionId": id, "mcpServers": []});
        let loaded = client.call("session/load", params).await;
        assert!(loaded["result"].is_object(), "{loaded}");
        client.call("session/prompt", say(id, "and now")).await;
    })
    .await;
    rig.provider.bodies().split_off(before)
}

#[tokio::test]
async fn a_queried_turn_is_saved_as_data_derived_and_a_plain_one_is_not() {
    let rig = Rig::new(&fresh("derived-save"), script());
    seed_sqlite(&rig.root.join("studio.sqlite3"), 2).await;
    let id = chat(&rig, settings(&rig, true)).await;
    let answered = rig.provider.bodies();
    assert!(
        answered[1].contains("ada"),
        "the query ran: {}",
        answered[1]
    );
    let record = saved(&rig, &id);
    assert_eq!(record["turns"][0]["database_derived"], true, "{record}");
    assert_eq!(record["turns"][1]["database_derived"], false, "{record}");
}

#[tokio::test]
async fn with_sharing_off_a_loaded_chat_sends_nothing_of_a_queried_turn() {
    let mut replies = script();
    replies.push(Reply::Text("after"));
    let rig = Rig::new(&fresh("derived-load"), replies);
    seed_sqlite(&rig.root.join("studio.sqlite3"), 2).await;
    let id = chat(&rig, settings(&rig, true)).await;
    let bodies = resumed_without_sharing(&rig, &id).await;
    assert!(!bodies.is_empty());
    for body in &bodies {
        assert!(!body.contains(DERIVED), "{body}");
        assert!(!body.contains("query the database"), "{body}");
    }
    assert!(
        bodies[0].contains(PLAIN),
        "the plain turn is replayed: {}",
        bodies[0]
    );
    // With sharing on again the queried turn is still there.
    assert_eq!(saved(&rig, &id)["turns"][0]["assistant"], DERIVED);
}

#[tokio::test]
async fn with_sharing_off_no_title_is_asked_for_from_a_queried_turn() {
    let rig = Rig::new(
        &fresh("derived-title"),
        vec![
            script().remove(0),
            Reply::Text(DERIVED),
            Reply::Status(401),
            Reply::Text("A Title"),
        ],
    );
    seed_sqlite(&rig.root.join("studio.sqlite3"), 2).await;
    let (_, id) = run(settings(&rig, true), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = create(client, &rig).await;
        client
            .call("session/prompt", say(&id, "query the database"))
            .await;
        id
    })
    .await;
    // The prompt fails, so the queried turn is still the chat's only answer.
    for body in resumed_without_sharing(&rig, &id).await {
        assert!(!body.contains(DERIVED), "{body}");
    }
    assert!(saved(&rig, &id).get("title").is_none());
}
