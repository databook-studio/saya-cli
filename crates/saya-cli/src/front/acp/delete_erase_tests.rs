//! A deleted chat leaves nothing of itself in the state folder or the sessions
//! folder: not a file, not a database row.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

const WORD: &str = "quokkaword";

/// Every file under the rig, but not the user's own folder, that holds `word`
/// in its name or its bytes.
fn holding(folder: &Path, skip: &Path, word: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path == skip {
            continue;
        }
        if path.is_dir() {
            found.extend(holding(&path, skip, word));
        }
        let named = entry.file_name().to_string_lossy().contains(word);
        let inside = fs::read(&path)
            .is_ok_and(|bytes| bytes.windows(word.len()).any(|w| w == word.as_bytes()));
        if named || inside {
            found.push(path);
        }
    }
    found
}

fn script() -> Vec<Reply> {
    let call = |name, arguments| Reply::Call { name, arguments };
    vec![
        call("shell", json!({"command": "echo quokkaword-command"})),
        Reply::Text("quokkaword first"),
        call(
            "write",
            json!({"path": "made.txt", "content": "quokkaword file"}),
        ),
        call(
            "write",
            json!({"path": "made.txt", "content": "quokkaword again"}),
        ),
        Reply::Text("quokkaword second"),
    ]
}

async fn prompt(client: &mut Client, session: &str, text: &str) {
    let params = json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]});
    let done = client.call("session/prompt", params).await;
    assert_eq!(done["result"]["stopReason"], "end_turn", "{done}");
}

/// A chat whose words are in every place a turn writes to.
async fn chat(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    for _ in 0..6 {
        client.policy.push_back(Perm::Select("allow_once"));
    }
    let params = json!({"cwd": rig.folder, "mcpServers": []});
    let opened = client.call("session/new", params).await;
    let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
    prompt(client, &id, "quokkaword run it").await;
    prompt(client, &id, "quokkaword write it").await;
    id
}

#[tokio::test]
async fn a_deleted_chat_leaves_nothing_behind() {
    let rig = Rig::new("erase-all", script());
    let root = rig.folder.parent().unwrap().to_path_buf();
    let (_, (id, before, deleted)) = run(rig.settings("coding"), async |client| {
        let id = chat(client, &rig).await;
        let before = holding(&root, &rig.folder, WORD);
        client.call("session/close", json!({"sessionId": id})).await;
        let deleted = client
            .call("session/delete", json!({"sessionId": id}))
            .await;
        (id, before, deleted)
    })
    .await;
    let kept = |name: &str| before.iter().any(|path| path.ends_with(name));
    assert!(
        kept("turn-0001")
            || before
                .iter()
                .any(|p| p.to_string_lossy().contains("rewind")),
        "{before:?}"
    );
    assert!(
        before
            .iter()
            .any(|path| path.ends_with("tool-events.jsonl")),
        "the chat did write its words down: {before:?}"
    );
    assert_eq!(deleted["result"], json!({}), "{deleted}");
    assert_eq!(holding(&root, &rig.folder, WORD), Vec::<PathBuf>::new());
    assert_eq!(holding(&root, &rig.folder, &id), Vec::<PathBuf>::new());
}

/// A read-only sessions folder: the delete is not finished, says so, keeps the
/// chat in the list, and finishes when the program starts again.
#[cfg(unix)]
#[tokio::test]
async fn a_delete_that_cannot_finish_says_so_and_finishes_later() {
    use std::os::unix::fs::PermissionsExt as _;
    let rig = Rig::new("erase-pending", script());
    let sessions = rig.settings("coding").session_dir;
    let mode = |bits| fs::set_permissions(&sessions, fs::Permissions::from_mode(bits)).unwrap();
    let (_, (id, refused, listed)) = run(rig.settings("coding"), async |client| {
        let id = chat(client, &rig).await;
        client.call("session/close", json!({"sessionId": id})).await;
        mode(0o500);
        let refused = client
            .call("session/delete", json!({"sessionId": id}))
            .await;
        let listed = client.call("session/list", json!({})).await;
        (id, refused, listed)
    })
    .await;
    mode(0o700);
    assert_eq!(refused["error"]["data"]["reason"], "pending", "{refused}");
    let rows = listed["result"]["sessions"].as_array().unwrap();
    assert!(
        rows.iter().any(|row| row["sessionId"] == id.as_str()),
        "{listed}"
    );
    let (_, after) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        client.call("session/list", json!({})).await
    })
    .await;
    assert_eq!(after["result"]["sessions"], json!([]), "{after}");
    let root = rig.folder.parent().unwrap().to_path_buf();
    assert_eq!(holding(&root, &rig.folder, &id), Vec::<PathBuf>::new());
}

/// A fork copies the conversation and owns no job of its source's: deleting the
/// source takes the job whole, and the fork keeps only its own saved turns.
#[tokio::test]
async fn a_fork_keeps_its_turns_and_none_of_the_sources_job() {
    let rig = Rig::new("erase-fork", script());
    let root = rig.folder.parent().unwrap().to_path_buf();
    let (_, (between, fork)) = run(rig.settings("coding"), async |client| {
        let source = chat(client, &rig).await;
        let params = json!({"sessionId": source, "cwd": rig.folder, "mcpServers": []});
        let forked = client.call("_saya/forkSession", params).await;
        let fork = forked["result"]["sessionId"].as_str().unwrap().to_owned();
        for id in [&source, &fork] {
            client.call("session/close", json!({"sessionId": id})).await;
        }
        let one = client
            .call("session/delete", json!({"sessionId": source}))
            .await;
        assert_eq!(one["result"], json!({}), "{one}");
        let between = holding(&root, &rig.folder, WORD);
        let two = client
            .call("session/delete", json!({"sessionId": fork}))
            .await;
        assert_eq!(two["result"], json!({}), "{two}");
        (between, fork)
    })
    .await;
    assert_eq!(between.len(), 1, "{between:?}");
    assert!(between[0].ends_with(format!("{fork}.json")), "{between:?}");
    assert_eq!(holding(&root, &rig.folder, WORD), Vec::<PathBuf>::new());
}
