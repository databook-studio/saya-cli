//! Chats that share a folder are deleted one by one: what keeps a delete back
//! is this chat's own work, never that another chat of the folder is open.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

const DELETE: &str = "session/delete";

fn replies(n: usize) -> Vec<Reply> {
    (0..n).map(|_| Reply::Text("fine")).collect()
}

/// A new chat with one turn behind it, so it has a job of its own.
async fn chat(client: &mut Client, rig: &Rig) -> String {
    let answer = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    let id = answer["result"]["sessionId"].as_str().unwrap().to_owned();
    let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "a question"}]});
    let done = client.call("session/prompt", prompt).await;
    assert_eq!(done["result"]["stopReason"], "end_turn", "{done}");
    id
}

async fn delete(client: &mut Client, id: &str, close_first: bool) -> Value {
    if close_first {
        client.call("session/close", json!({"sessionId": id})).await;
    }
    client.call(DELETE, json!({"sessionId": id})).await
}

#[tokio::test]
async fn either_of_two_chats_is_deleted_while_the_other_is_open() {
    for (label, victim, close_first) in [
        ("first-closed", 0, true),
        ("first-open", 0, false),
        ("second-closed", 1, true),
        ("second-open", 1, false),
    ] {
        let rig = Rig::new(&format!("del-two-{label}"), replies(3));
        let (_, (deleted, other)) = run(rig.settings("coding"), async |client| {
            client.initialize().await;
            let ids = [chat(client, &rig).await, chat(client, &rig).await];
            let deleted = delete(client, &ids[victim], close_first).await;
            // The other chat goes on working.
            let prompt = json!({"sessionId": ids[1 - victim],
                "prompt": [{"type": "text", "text": "still here?"}]});
            (deleted, client.call("session/prompt", prompt).await)
        })
        .await;
        assert_eq!(deleted["result"], json!({}), "{label}: {deleted}");
        assert_eq!(
            other["result"]["stopReason"], "end_turn",
            "{label}: {other}"
        );
    }
}

#[tokio::test]
async fn five_chats_of_one_folder_go_in_any_order() {
    let rig = Rig::new("del-five", replies(5));
    let (_, answers) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let mut ids = Vec::new();
        for at in 0..5 {
            // Four chats are open at once, the most there may be.
            if at == 4 {
                client
                    .call("session/close", json!({"sessionId": ids[0]}))
                    .await;
            }
            ids.push(chat(client, &rig).await);
        }
        let mut answers = Vec::new();
        for (at, close_first) in [(2, true), (0, false), (4, true), (1, false), (3, true)] {
            answers.push(delete(client, &ids[at], close_first).await);
        }
        answers
    })
    .await;
    for answer in answers {
        assert_eq!(answer["result"], json!({}), "{answer}");
    }
}

/// After a restart the chats are old records; one of the folder is open again.
#[tokio::test]
async fn a_saved_chat_is_deleted_while_another_is_resumed() {
    let rig = Rig::new("del-restart", replies(2));
    let (_, ids) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        [chat(client, &rig).await, chat(client, &rig).await]
    })
    .await;
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let load = json!({"sessionId": ids[0], "cwd": rig.folder, "mcpServers": []});
        client.call("session/load", load).await;
        client.call(DELETE, json!({"sessionId": ids[1]})).await
    })
    .await;
    assert_eq!(answer["result"], json!({}), "{answer}");
}

/// Somebody else who has this very chat open keeps it; who has its neighbour
/// open does not.
#[tokio::test]
async fn a_chat_held_elsewhere_is_kept() {
    let rig = Rig::new("del-held", replies(2));
    let (_, ids) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        [chat(client, &rig).await, chat(client, &rig).await]
    })
    .await;
    let sessions = rig.settings("coding").session_dir;
    let store = saya_store::FsSessionStore::new(&sessions);
    let held = saya_harness::session_lifecycle::acquire_session_lock(
        &store,
        &sessions.join(&ids[0]),
        &ids[0],
    )
    .expect("the lock is free once the engine is gone");
    let (_, (kept, neighbour)) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let kept = client.call(DELETE, json!({"sessionId": ids[0]})).await;
        (
            kept,
            client.call(DELETE, json!({"sessionId": ids[1]})).await,
        )
    })
    .await;
    drop(held);
    assert_eq!(kept["error"]["data"]["reason"], "running", "{kept}");
    assert_eq!(neighbour["result"], json!({}), "{neighbour}");
}

#[tokio::test]
async fn a_fork_and_its_source_are_each_deleted_while_the_other_is_open() {
    for victim in [0, 1] {
        let rig = Rig::new(&format!("del-fork-{victim}"), replies(2));
        let (_, (forked, deleted)) = run(rig.settings("coding"), async |client| {
            client.initialize().await;
            let source = chat(client, &rig).await;
            let params = json!({"sessionId": source, "cwd": rig.folder, "mcpServers": []});
            let forked = client.call("_saya/forkSession", params).await;
            let fork = forked["result"]["sessionId"].as_str().map(str::to_owned);
            let ids = [source, fork.clone().unwrap_or_default()];
            (forked, delete(client, &ids[victim], true).await)
        })
        .await;
        assert!(forked["result"]["sessionId"].is_string(), "{forked}");
        assert_eq!(deleted["result"], json!({}), "{victim}: {deleted}");
    }
}

#[tokio::test]
async fn chats_with_no_folder_are_deleted_beside_each_other() {
    let rig = Rig::in_checkout("del-nofolder", replies(2));
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let ids = [chat(client, &rig).await, chat(client, &rig).await];
        delete(client, &ids[1], true).await
    })
    .await;
    assert_eq!(answer["result"], json!({}), "{answer}");
}
