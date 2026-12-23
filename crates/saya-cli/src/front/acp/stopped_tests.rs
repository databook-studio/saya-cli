//! A turn that was cancelled, or failed, is remembered: the next turn (in this
//! process or after `session/load`) sees the request, what the agent had
//! written and how it ended.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

const PARTIAL: &[&str] = &[
    "half ", "of ", "an ", "answer ", "a ", "b ", "c ", "d ", "e ", "f ", "g ", "h ", "i ", "j ",
    "k ", "l ",
];

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn say(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

/// Sends `text` and cancels once the answer has started to stream.
async fn cancelled(client: &mut Client, session: &str, text: &str) -> Value {
    let pending = client.begin("session/prompt", say(session, text)).await;
    let started = |client: &Client| {
        client.notes.iter().any(|note| {
            note["params"]["update"]["content"]["text"]
                .as_str()
                .is_some_and(|text| text.starts_with("half"))
        })
    };
    while !started(client) {
        client.pump().await;
    }
    client
        .notify("session/cancel", json!({"sessionId": session}))
        .await;
    client.finish(pending).await
}

/// The roles and text of a request's conversation, without the system prompt.
fn conversation(body: &str) -> Vec<(String, String)> {
    let body: Value = serde_json::from_str(body).expect("a request body is JSON");
    body["messages"]
        .as_array()
        .expect("a request has messages")
        .iter()
        .filter(|message| message["role"] != "system")
        .map(|message| {
            let text = match &message["content"] {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            (message["role"].as_str().unwrap().to_owned(), text)
        })
        .collect()
}

/// No two user messages in a row and no empty assistant message.
fn well_formed(body: &str) {
    let turns = conversation(body);
    for pair in turns.windows(2) {
        assert!(
            !(pair[0].0 == "user" && pair[1].0 == "user"),
            "two user messages in a row: {turns:?}"
        );
    }
    assert!(
        turns
            .iter()
            .all(|(role, text)| role != "assistant" || !text.trim().is_empty() || text == "null"),
        "{turns:?}"
    );
}

/// The assistant message answering `request` in a provider body.
fn answer_to(body: &str, request: &str) -> String {
    let turns = conversation(body);
    let at = turns
        .iter()
        .position(|(role, text)| role == "user" && text.contains(request))
        .unwrap_or_else(|| panic!("no `{request}` in {turns:?}"));
    let (role, text) = &turns[at + 1];
    assert_eq!(role, "assistant", "{turns:?}");
    text.clone()
}

fn stopped_write() -> Vec<Reply> {
    vec![
        Reply::Write {
            path: "out.txt",
            content: "one",
        },
        Reply::Chunks(PARTIAL),
        Reply::Text("carried on"),
    ]
}

#[tokio::test]
async fn a_cancelled_turn_is_remembered_by_the_next_turn() {
    let rig = Rig::new("stopped-cancel", stopped_write());
    let (_, (stopped, next, bodies)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = open(client, &rig).await;
        let stopped = cancelled(client, &id, "make it one").await;
        let next = client.call("session/prompt", say(&id, "carry on")).await;
        (stopped, next, rig.provider.bodies())
    })
    .await;
    assert_eq!(stopped["result"]["stopReason"], "cancelled", "{stopped}");
    assert_eq!(
        stopped["result"]["_meta"]["saya"]["messageId"], "msg-1",
        "{stopped}"
    );
    assert_eq!(next["result"]["stopReason"], "end_turn", "{next}");
    let last = bodies.last().unwrap();
    well_formed(last);
    let remembered = answer_to(last, "make it one");
    assert!(remembered.starts_with("half"), "{remembered}");
    assert!(remembered.contains("not finished"), "{remembered}");
    assert!(remembered.contains("the user stopped it"), "{remembered}");
    assert!(remembered.contains("out.txt"), "{remembered}");
}

#[tokio::test]
async fn a_refused_turn_is_remembered_so_try_again_works() {
    let body = r#"{"error":{"message":"Incorrect API key sk-abc123SECRETKEYVALUE99"}}"#;
    let rig = Rig::new(
        "stopped-401",
        vec![Reply::Refused(401, body), Reply::Text("done")],
    );
    let (_, (refused, bodies)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let refused = client
            .call("session/prompt", say(&id, "do the thing"))
            .await;
        client.call("session/prompt", say(&id, "try again")).await;
        (refused, rig.provider.bodies())
    })
    .await;
    assert!(refused["error"].is_object(), "{refused}");
    let last = bodies.last().unwrap();
    well_formed(last);
    let remembered = answer_to(last, "do the thing");
    assert!(remembered.contains("not finished"), "{remembered}");
    assert!(remembered.contains("it failed"), "{remembered}");
    assert!(!remembered.contains("SECRET"), "{remembered}");
}

#[tokio::test]
async fn a_stopped_turn_is_replayed_and_remembered_after_load() {
    let rig = Rig::new("stopped-load", stopped_write());
    let (_, id) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = open(client, &rig).await;
        cancelled(client, &id, "make it one").await;
        id
    })
    .await;
    let (_, (replayed, listed, bodies)) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        client
            .call(
                "session/load",
                json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []}),
            )
            .await;
        let replayed = client.notes.clone();
        client.call("session/prompt", say(&id, "carry on")).await;
        let listed = client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        (replayed, listed, rig.provider.bodies())
    })
    .await;
    let updates: Vec<&Value> = replayed.iter().map(|n| &n["params"]["update"]).collect();
    let text = |kind: &str| -> String {
        updates
            .iter()
            .filter(|u| u["sessionUpdate"] == kind)
            .filter_map(|u| u["content"]["text"].as_str())
            .collect()
    };
    assert_eq!(text("user_message_chunk"), "make it one");
    assert!(text("agent_message_chunk").starts_with("half"));
    assert!(
        !text("agent_message_chunk").contains("not finished"),
        "the engine's note is not the agent's words"
    );
    let ended = updates
        .iter()
        .map(|u| &u["_meta"]["saya"])
        .find(|saya| saya["ended"].is_object())
        .unwrap_or_else(|| panic!("no ending frame: {updates:?}"));
    assert_eq!(ended["messageId"], "msg-1");
    assert_eq!(ended["ended"]["how"], "cancelled");
    assert_eq!(ended["ended"]["files"], json!(["out.txt"]));
    let last = bodies.last().unwrap();
    well_formed(last);
    assert!(answer_to(last, "make it one").contains("not finished"));
    assert_eq!(listed["result"]["sessions"][0]["title"], "make it one");
}

async fn rewind(client: &mut Client, session: &str, n: usize, scope: &str) -> Value {
    let params = json!({
        "sessionId": session, "messageId": format!("msg-{n}"), "scope": scope, "dryRun": false
    });
    client.call("_saya/rewind", params).await
}

/// Three turns: `msg-1` writes `one`, `msg-2` writes `two` and is stopped,
/// `msg-3` writes `three`.
fn around_a_stop() -> Vec<Reply> {
    let write = |content| Reply::Write {
        path: "out.txt",
        content,
    };
    vec![
        write("one"),
        Reply::Text("wrote one"),
        write("two"),
        Reply::Chunks(PARTIAL),
        write("three"),
        Reply::Text("wrote three"),
        Reply::Text("after"),
    ]
}

async fn three_turns(client: &mut Client, rig: &Rig) -> String {
    for _ in 0..3 {
        client.policy.push_back(Perm::Select("allow_once"));
    }
    let id = open(client, rig).await;
    client.call("session/prompt", say(&id, "make it one")).await;
    cancelled(client, &id, "make it two").await;
    client
        .call("session/prompt", say(&id, "make it three"))
        .await;
    id
}

fn contents(rig: &Rig) -> String {
    std::fs::read_to_string(rig.folder.join("out.txt")).unwrap()
}

#[tokio::test]
async fn files_rewind_to_before_at_and_after_a_stopped_turn() {
    for (message, expected) in [(1, "one"), (2, "two"), (3, "three")] {
        let rig = Rig::new(&format!("stopped-rw-{message}"), around_a_stop());
        let (_, result) = run(rig.settings("coding"), async |client| {
            let id = three_turns(client, &rig).await;
            rewind(client, &id, message, "files").await
        })
        .await;
        assert!(result["result"].is_object(), "{message}: {result}");
        assert_eq!(contents(&rig), expected, "msg-{message}: {result}");
    }
}

#[tokio::test]
async fn the_conversation_rewinds_around_a_stopped_turn() {
    for (upto, keeps_stopped) in [(1, false), (2, true), (3, true)] {
        let rig = Rig::new(&format!("stopped-conv-{upto}"), around_a_stop());
        let (_, (result, bodies)) = run(rig.settings("coding"), async |client| {
            let id = three_turns(client, &rig).await;
            let result = rewind(client, &id, upto, "conversation").await;
            client.call("session/prompt", say(&id, "and now")).await;
            (result, rig.provider.bodies())
        })
        .await;
        assert_eq!(result["result"]["turnsRemoved"], 3 - upto, "{result}");
        let last = bodies.last().unwrap();
        well_formed(last);
        assert_eq!(last.contains("make it two"), keeps_stopped, "{upto}");
        assert_eq!(last.contains("make it three"), upto == 3, "{upto}");
    }
}
