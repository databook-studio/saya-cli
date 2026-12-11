//! `session/close`: a running turn is cancelled, the record's lock and the
//! slot are released, and the id answers as a resource that is not found.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_closed_session_answers_resource_not_found_to_every_later_request() {
    let rig = Rig::new("close-gone", vec![Reply::Text("fine")]);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let closed = client.call("session/close", json!({"sessionId": id})).await;
        let again = client.call("session/close", json!({"sessionId": id})).await;
        let prompted = client.call("session/prompt", prompt(&id, "hi")).await;
        let mode = client
            .call(
                "session/set_mode",
                json!({"sessionId": id, "modeId": "ask"}),
            )
            .await;
        [closed, again, prompted, mode]
    })
    .await;
    assert_eq!(answers[0]["result"], json!({}), "{}", answers[0]);
    for later in &answers[1..] {
        assert_eq!(later["error"]["code"], -32002, "{later}");
    }
}

#[tokio::test]
async fn closing_a_session_that_never_existed_is_resource_not_found() {
    let rig = Rig::new("close-unknown", vec![]);
    let (_, (unknown, missing)) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let unknown = client
            .call("session/close", json!({"sessionId": "nope"}))
            .await;
        let missing = client.call("session/close", json!({})).await;
        (unknown, missing)
    })
    .await;
    assert_eq!(unknown["error"]["code"], -32002, "{unknown}");
    assert_eq!(missing["error"]["code"], -32602, "{missing}");
}

#[tokio::test]
async fn closing_cancels_the_turn_in_flight_and_that_prompt_answers_cancelled() {
    let rig = Rig::new("close-running", vec![Reply::Text("never finished")]);
    rig.provider.hold_first();
    let (_, (closed, prompted)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .send(json!({"jsonrpc":"2.0","id":80,"method":"session/prompt","params":prompt(&id, "go")}))
            .await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        client
            .send(json!({"jsonrpc":"2.0","id":81,"method":"session/close","params":{"sessionId": id}}))
            .await;
        let mut answers = Vec::new();
        while answers.len() < 2 {
            answers.push(client.answer().await);
        }
        rig.provider.release();
        let find = |wanted: u64| answers.iter().find(|a| a["id"] == wanted).cloned().unwrap();
        (find(81), find(80))
    })
    .await;
    assert_eq!(prompted["result"]["stopReason"], "cancelled", "{prompted}");
    assert_eq!(closed["result"], json!({}), "{closed}");
}

#[tokio::test]
async fn closing_releases_the_record_so_the_session_can_be_loaded_again() {
    let rig = Rig::new("close-lock", vec![Reply::Text("fine")]);
    let (_, (closed, loaded)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .call("session/prompt", prompt(&id, "remember me"))
            .await;
        let closed = client.call("session/close", json!({"sessionId": id})).await;
        let loaded = client
            .call(
                "session/load",
                json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []}),
            )
            .await;
        (closed, loaded)
    })
    .await;
    assert_eq!(closed["result"], json!({}), "{closed}");
    assert!(loaded["result"]["modes"].is_object(), "{loaded}");
}

#[tokio::test]
async fn closing_frees_a_slot_of_the_four_open_sessions() {
    let rig = Rig::new("close-slot", vec![]);
    let (_, (refused, reopened)) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let mut ids = Vec::new();
        for _ in 0..4 {
            let opened = client
                .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
                .await;
            ids.push(opened["result"]["sessionId"].as_str().unwrap().to_owned());
        }
        let refused = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        client
            .call("session/close", json!({"sessionId": ids[0]}))
            .await;
        let reopened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        (refused, reopened)
    })
    .await;
    assert!(refused["error"].is_object(), "{refused}");
    assert!(reopened["result"]["sessionId"].is_string(), "{reopened}");
}

#[tokio::test]
async fn a_turn_that_does_not_stop_keeps_the_session_open_and_locked() {
    let rig = Rig::new("close-stuck", vec![Reply::Text("never finished")]);
    rig.provider.hold_first();
    let gate = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut settings = rig.settings("coding");
    settings.close_wait = std::time::Duration::from_millis(300);
    settings.close_gate = Some(gate.clone());
    let (_, (closed, mode, loaded, again)) = run(settings, async |client| {
        let id = open(client, &rig).await;
        client
            .send(json!({"jsonrpc":"2.0","id":90,"method":"session/prompt","params":prompt(&id, "go")}))
            .await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        client
            .send(json!({"jsonrpc":"2.0","id":91,"method":"session/close","params":{"sessionId": id}}))
            .await;
        // The gate is shut: the wait cannot count the turn as stopped, whatever
        // the load, so the close answers its error and the prompt its stop.
        let mut first = Vec::new();
        while first.len() < 2 {
            first.push(client.answer().await);
        }
        let closed = first.iter().find(|a| a["id"] == 91).cloned().unwrap();
        let mode = client
            .call("session/set_mode", json!({"sessionId": id, "modeId": "ask"}))
            .await;
        let loaded = client
            .call(
                "session/load",
                json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []}),
            )
            .await;
        rig.provider.release();
        gate.store(true, std::sync::atomic::Ordering::Release);
        let again = client.call("session/close", json!({"sessionId": id})).await;
        (closed, mode, loaded, again)
    })
    .await;
    assert_eq!(closed["error"]["code"], -32001, "{closed}");
    let message = closed["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("did not stop") && message.contains("still open"),
        "{message}"
    );
    assert_ne!(mode["error"]["code"], -32002, "still open: {mode}");
    assert!(
        loaded["error"].is_object(),
        "the lock is still held: {loaded}"
    );
    assert_eq!(again["result"], json!({}), "{again}");
}
