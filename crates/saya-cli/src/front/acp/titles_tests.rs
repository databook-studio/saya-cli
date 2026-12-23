//! Titles a host asked for: one small request names a chat after its first
//! answer, beside the chat, and a host that did not ask sends what it always
//! sent.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

fn asking() -> Value {
    json!({"_meta": {"saya": {"generateTitles": true}}})
}

async fn open(client: &mut Client, rig: &Rig, capabilities: Option<Value>) -> String {
    match capabilities {
        Some(capabilities) => client.initialize_with(capabilities).await,
        None => client.initialize().await,
    };
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn titles(notes: &[Value]) -> Vec<String> {
    notes
        .iter()
        .filter_map(|note| {
            let update = &note["params"]["update"];
            (update["sessionUpdate"] == "session_info_update")
                .then(|| update["title"].as_str().map(str::to_owned))
                .flatten()
        })
        .collect()
}

/// Reads frames until `count` titles arrived (each frame wait is bounded).
async fn titles_until(client: &mut Client, count: usize) -> Vec<String> {
    while titles(&client.notes).len() < count {
        let seen = client.notes.len() + 1;
        client.notes_until(seen).await;
    }
    titles(&client.notes)
}

fn record(rig: &Rig, id: &str) -> Value {
    let path = rig.root.join("sessions").join(format!("{id}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[tokio::test]
async fn a_host_that_asks_gets_a_model_written_title_once() {
    let rig = Rig::new(
        "titles-asked",
        vec![
            Reply::Text("the parser is tidy"),
            Reply::Text("\"Tidying the parser module.\""),
            Reply::Text("again"),
        ],
    );
    let (_, (id, sent, listed, usage)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, Some(asking())).await;
        client
            .call("session/prompt", prompt(&id, "tidy the parser"))
            .await;
        let sent = titles_until(client, 2).await;
        client
            .call("session/prompt", prompt(&id, "and again"))
            .await;
        let listed = client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        client.notes.clear();
        client.call("session/prompt", prompt(&id, "/usage")).await;
        let usage = serde_json::to_string(&client.notes).unwrap();
        (id, sent, listed, usage)
    })
    .await;
    assert_eq!(sent, ["tidy the parser", "Tidying the parser module"]);
    assert_eq!(
        listed["result"]["sessions"][0]["title"],
        "Tidying the parser module"
    );
    assert_eq!(record(&rig, &id)["title"], "Tidying the parser module");
    let bodies = rig.provider.bodies();
    assert_eq!(bodies.len(), 3, "tried once");
    assert!(bodies[1].contains("tidy the parser"), "{}", bodies[1]);
    assert!(bodies[1].contains("the parser is tidy"), "{}", bodies[1]);
    assert!(!bodies[1].contains("\"tools\""), "{}", bodies[1]);
    assert!(usage.contains("1 request"), "{usage}");
    assert!(usage.contains("Prompt tokens: 10"), "{usage}");
}

#[tokio::test]
async fn a_host_that_does_not_ask_sends_no_extra_request() {
    let rig = Rig::new("titles-silent", vec![Reply::Text("one")]);
    let (_, sent) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, None).await;
        client
            .call("session/prompt", prompt(&id, "tidy the parser"))
            .await;
        client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        titles(&client.notes)
    })
    .await;
    assert_eq!(sent, ["tidy the parser"]);
    assert_eq!(rig.provider.bodies().len(), 1);
}

#[tokio::test]
async fn a_failing_title_request_fails_nothing_and_is_not_retried() {
    let rig = Rig::new(
        "titles-fail",
        vec![Reply::Text("one"), Reply::Status(500), Reply::Text("two")],
    );
    let (_, (second, listed)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, Some(asking())).await;
        client.call("session/prompt", prompt(&id, "first")).await;
        for _ in 0..600 {
            if rig.provider.arrived() >= 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let second = client.call("session/prompt", prompt(&id, "second")).await;
        let listed = client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        (second, listed)
    })
    .await;
    assert_eq!(second["result"]["stopReason"], "end_turn", "{second}");
    assert_eq!(listed["result"]["sessions"][0]["title"], "first");
    assert_eq!(rig.provider.bodies().len(), 3);
}

/// A request still waiting on the provider ends with the session.
#[tokio::test]
async fn closing_the_session_drops_a_title_still_in_flight() {
    let rig = Rig::new(
        "titles-close",
        vec![Reply::Text("one"), Reply::Text("Never Seen")],
    );
    rig.provider.hold_request(1);
    let (_, (id, closed)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, Some(asking())).await;
        client.call("session/prompt", prompt(&id, "first")).await;
        for _ in 0..600 {
            if rig.provider.arrived() >= 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let closed = client.call("session/close", json!({"sessionId": id})).await;
        rig.provider.release();
        (id, closed)
    })
    .await;
    assert!(closed.get("result").is_some(), "{closed}");
    assert!(record(&rig, &id).get("title").is_none());
}
