//! `_saya/forkSession`: a new session holding the conversation up to a
//! message, in the same folder, the original untouched.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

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

/// Prompts `text` and returns the message id the answer names.
async fn ask(client: &mut Client, session: &str, text: &str) -> String {
    let answer = client.call("session/prompt", say(session, text)).await;
    answer["result"]["_meta"]["saya"]["messageId"]
        .as_str()
        .unwrap_or_else(|| panic!("no message id: {answer}"))
        .to_owned()
}

fn two_answers() -> Vec<Reply> {
    vec![
        Reply::Text("first answer"),
        Reply::Text("second answer"),
        Reply::Text("third answer"),
        Reply::Text("fourth answer"),
    ]
}

#[tokio::test]
async fn each_answered_prompt_names_its_message() {
    let rig = Rig::new("fork-ids", two_answers());
    let (_, ids) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        vec![
            ask(client, &id, "question one").await,
            ask(client, &id, "question two").await,
        ]
    })
    .await;
    assert_eq!(ids, ["msg-1", "msg-2"]);
}

#[tokio::test]
async fn a_fork_holds_the_conversation_up_to_the_message_and_the_original_is_untouched() {
    let rig = Rig::new("fork-cut", two_answers());
    let (_, (forked, original)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let first = ask(client, &id, "question one").await;
        ask(client, &id, "question two").await;
        let forked = client
            .call(
                "_saya/forkSession",
                json!({"sessionId": id, "messageId": first}),
            )
            .await;
        let new = forked["result"]["sessionId"].as_str().unwrap().to_owned();
        assert_ne!(new, id);
        client
            .call("session/prompt", say(&new, "question three"))
            .await;
        client
            .call("session/prompt", say(&id, "question four"))
            .await;
        (forked, id)
    })
    .await;
    assert!(forked["result"]["sessionId"].is_string(), "{forked}");
    let bodies = rig.provider.bodies();
    let in_fork = &bodies[2];
    assert!(in_fork.contains("question one") && in_fork.contains("first answer"));
    assert!(
        !in_fork.contains("question two") && !in_fork.contains("second answer"),
        "the fork stops at the named message: {in_fork}"
    );
    let in_original = &bodies[3];
    assert!(in_original.contains("question two"), "{in_original}");
    assert!(!in_original.contains("question three"));
    assert!(!original.is_empty());
}

#[tokio::test]
async fn without_a_message_the_whole_conversation_is_forked_in_the_same_folder() {
    let rig = Rig::new("fork-all", two_answers());
    let (_, (forked, listed)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        ask(client, &id, "question one").await;
        ask(client, &id, "question two").await;
        let forked = client
            .call("_saya/forkSession", json!({"sessionId": id}))
            .await;
        let new = forked["result"]["sessionId"].as_str().unwrap().to_owned();
        client
            .call("session/prompt", say(&new, "question three"))
            .await;
        let listed = client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        (forked, listed)
    })
    .await;
    assert!(forked["result"]["sessionId"].is_string(), "{forked}");
    let bodies = rig.provider.bodies();
    assert!(bodies[2].contains("question two"), "{}", bodies[2]);
    let sessions = listed["result"]["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2, "{listed}");
    let folder = rig.folder.display().to_string();
    assert!(sessions.iter().all(|row| row["cwd"] == folder.as_str()));
}

#[tokio::test]
async fn bad_requests_are_refused() {
    let rig = Rig::new("fork-bad", two_answers());
    let (_, answers) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        ask(client, &id, "question one").await;
        let mut answers = Vec::new();
        for params in [
            json!({"sessionId": id, "messageId": "msg-9"}),
            json!({"sessionId": id, "messageId": "nope"}),
            json!({"sessionId": id, "messageId": 3}),
            json!({"sessionId": "ghost"}),
            json!({}),
        ] {
            answers.push(client.call("_saya/forkSession", params).await);
        }
        answers
    })
    .await;
    let codes: Vec<i64> = answers
        .iter()
        .map(|a| a["error"]["code"].as_i64().unwrap_or_default())
        .collect();
    assert_eq!(
        codes,
        [-32602, -32602, -32602, -32002, -32602],
        "{answers:?}"
    );
}

#[tokio::test]
async fn a_fork_is_refused_while_the_session_is_busy() {
    let rig = Rig::new("fork-busy", two_answers());
    rig.provider.hold_first();
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .send(
                json!({"jsonrpc":"2.0","id":80,"method":"session/prompt","params":say(&id, "go")}),
            )
            .await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let answer = client
            .call("_saya/forkSession", json!({"sessionId": id}))
            .await;
        rig.provider.release();
        client.answer().await;
        answer
    })
    .await;
    assert_eq!(answer["error"]["code"], -32001, "{answer}");
}

#[tokio::test]
async fn the_open_session_limit_still_holds() {
    let rig = Rig::new("fork-limit", two_answers());
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        ask(client, &id, "question one").await;
        for n in 0..3 {
            let folder = rig.root.join(format!("other-{n}"));
            std::fs::create_dir_all(&folder).unwrap();
            client
                .call("session/new", json!({"cwd": folder, "mcpServers": []}))
                .await;
        }
        client
            .call("_saya/forkSession", json!({"sessionId": id}))
            .await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32600, "{answer}");
}
