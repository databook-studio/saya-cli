//! Sessions are recorded like every other surface's, and `session/load` takes
//! one back: its turns replayed, its conversation carried into the next request.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

async fn new_session(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn two_answers() -> Vec<Reply> {
    vec![Reply::Text("first answer"), Reply::Text("second answer")]
}

#[tokio::test]
async fn an_answered_turn_is_recorded_for_the_next_process_to_load() {
    use saya_store::SessionStore;
    let rig = Rig::new("record", two_answers());
    let (_, id) = run(rig.settings("coding"), async |client| {
        let id = new_session(client, &rig).await;
        client
            .call("session/prompt", prompt(&id, "remember the owl"))
            .await;
        id
    })
    .await;
    let store = saya_store::FsSessionStore::new(rig.root.join("sessions"));
    let record = store
        .load(&id)
        .await
        .unwrap()
        .expect("the session was recorded");
    assert_eq!(record.turns.len(), 1);
    assert_eq!(record.turns[0].user, "remember the owl");
    assert_eq!(record.turns[0].assistant, "first answer");
    assert!(record.run.is_some(), "the record links the run it ran on");
}

#[tokio::test]
async fn load_replays_the_turns_and_the_next_request_carries_them() {
    let rig = Rig::new("load", two_answers());
    let (_, id) = run(rig.settings("coding"), async |client| {
        let id = new_session(client, &rig).await;
        client
            .call("session/prompt", prompt(&id, "remember the owl"))
            .await;
        id
    })
    .await;

    let (_, (loaded, notes, answer)) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let loaded = client
            .call(
                "session/load",
                json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []}),
            )
            .await;
        let seen = client.notes.clone();
        let answer = client.call("session/prompt", prompt(&id, "and now?")).await;
        (loaded, seen, answer)
    })
    .await;
    assert!(
        loaded["result"]["modes"]["currentModeId"].is_string(),
        "{loaded}"
    );
    let replayed: Vec<(String, String)> = notes
        .iter()
        .map(|n| &n["params"]["update"])
        .filter_map(|u| {
            let tag = u["sessionUpdate"].as_str()?;
            tag.ends_with("_message_chunk").then(|| {
                (
                    tag.to_owned(),
                    u["content"]["text"].as_str().unwrap().to_owned(),
                )
            })
        })
        .collect();
    assert_eq!(
        replayed,
        [
            (
                "user_message_chunk".to_owned(),
                "remember the owl".to_owned()
            ),
            ("agent_message_chunk".to_owned(), "first answer".to_owned()),
        ]
    );
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    let bodies = rig.provider.bodies();
    let last = bodies.last().unwrap();
    assert!(
        last.contains("remember the owl") && last.contains("first answer"),
        "{last}"
    );
}

#[tokio::test]
async fn load_refuses_what_it_cannot_take() {
    let rig = Rig::new("load-bad", vec![]);
    let (_, (unknown, again)) = run(rig.settings("coding"), async |client| {
        let id = new_session(client, &rig).await;
        let unknown = client
            .call(
                "session/load",
                json!({"sessionId": "nope", "cwd": rig.folder, "mcpServers": []}),
            )
            .await;
        let again = client
            .call(
                "session/load",
                json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []}),
            )
            .await;
        (unknown, again)
    })
    .await;
    assert!(unknown["error"].is_object(), "{unknown}");
    assert_eq!(again["error"]["code"], -32602, "{again}");
}
