//! `session/list`: this folder's recorded sessions, newest first and bounded,
//! with the fields the pinned schema defines.

use saya_store::{FsSessionStore, RedactedSession, RedactedTurn, SessionStore};
use serde_json::{Value, json};

use super::fixture::{Rig, shown};
use super::test_client::{Client, bare_settings, run};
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

#[tokio::test]
async fn initialize_advertises_list_and_close_as_empty_capability_objects() {
    let (_, answer) = run(bare_settings(), async |client| client.initialize().await).await;
    let caps = &answer["result"]["agentCapabilities"]["sessionCapabilities"];
    assert_eq!(caps["list"], json!({}), "{answer}");
    assert_eq!(caps["close"], json!({}), "{answer}");
}

#[tokio::test]
async fn a_folder_with_no_recorded_session_lists_none() {
    let rig = Rig::new("list-none", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        client
            .call("session/list", json!({"cwd": rig.folder}))
            .await
    })
    .await;
    assert_eq!(answer["result"]["sessions"], json!([]), "{answer}");
}

#[tokio::test]
async fn an_answered_session_is_listed_with_the_schema_fields() {
    let rig = Rig::new("list-one", vec![Reply::Text("fine")]);
    let (_, (id, answer)) = run(rig.settings("coding"), async |client| {
        let id = new_session(client, &rig).await;
        client
            .call("session/prompt", prompt(&id, "tidy the parser"))
            .await;
        let answer = client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        (id, answer)
    })
    .await;
    let sessions = answer["result"]["sessions"].as_array().expect("an array");
    assert_eq!(sessions.len(), 1, "{answer}");
    let row = &sessions[0];
    assert_eq!(row["sessionId"], id);
    assert_eq!(row["cwd"], shown(&rig.folder));
    assert_eq!(row["title"], "tidy the parser");
    let stamp = row["updatedAt"].as_str().expect("an ISO 8601 stamp");
    assert!(stamp.ends_with('Z') && stamp.contains('T'), "{stamp}");
    assert!(answer["result"].get("nextCursor").is_none(), "{answer}");
}

#[tokio::test]
async fn another_folders_sessions_are_not_listed() {
    let rig = Rig::new("list-other", vec![Reply::Text("fine")]);
    let other = rig.root.join("elsewhere");
    std::fs::create_dir(&other).unwrap();
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = new_session(client, &rig).await;
        client.call("session/prompt", prompt(&id, "hello")).await;
        client.call("session/list", json!({"cwd": other})).await
    })
    .await;
    assert_eq!(answer["result"]["sessions"], json!([]), "{answer}");
}

#[tokio::test]
async fn a_cwd_that_is_not_absolute_is_invalid_params() {
    let (_, answer) = run(bare_settings(), async |client| {
        client.initialize().await;
        client
            .call("session/list", json!({"cwd": "relative/dir"}))
            .await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32602, "{answer}");
}

#[tokio::test]
async fn the_listing_is_the_newest_fifty() {
    let rig = Rig::new("list-bound", vec![]);
    let store = FsSessionStore::new(rig.root.join("sessions"));
    for number in 0..53 {
        let record = RedactedSession {
            id: format!("seeded-{number:03}"),
            workspace_root: Some(rig.folder.display().to_string()),
            turns: vec![RedactedTurn {
                user: format!("question {number}"),
                assistant: "answer".to_owned(),
                ..RedactedTurn::default()
            }],
            ..RedactedSession::default()
        };
        store.save(record).await.expect("the record saves");
    }
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        client
            .call("session/list", json!({"cwd": rig.folder}))
            .await
    })
    .await;
    let sessions = answer["result"]["sessions"].as_array().expect("an array");
    assert_eq!(sessions.len(), 50, "{answer}");
}

#[tokio::test]
async fn a_session_that_only_ran_a_built_in_is_listed_with_its_folder_and_time() {
    let rig = Rig::new("list-slash-only", vec![]);
    let (_, (id, answer)) = run(rig.settings("coding"), async |client| {
        let id = new_session(client, &rig).await;
        client.call("session/prompt", prompt(&id, "/help")).await;
        let answer = client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        (id, answer)
    })
    .await;
    let sessions = answer["result"]["sessions"].as_array().expect("an array");
    assert_eq!(sessions.len(), 1, "{answer}");
    assert_eq!(sessions[0]["sessionId"], id);
    assert_eq!(sessions[0]["cwd"], shown(&rig.folder));
    assert!(sessions[0]["updatedAt"].is_string(), "{answer}");
}

#[tokio::test]
async fn a_session_that_ran_nothing_is_not_listed() {
    let rig = Rig::new("list-idle", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        new_session(client, &rig).await;
        client
            .call("session/list", json!({"cwd": rig.folder}))
            .await
    })
    .await;
    assert_eq!(answer["result"]["sessions"], json!([]), "{answer}");
}

/// One saved record in `folder`, a little after the one before it.
async fn seed(store: &FsSessionStore, id: &str, folder: Option<String>) {
    let record = RedactedSession {
        id: id.to_owned(),
        workspace_root: folder,
        turns: vec![RedactedTurn {
            user: format!("question {id}"),
            assistant: "answer".to_owned(),
            ..RedactedTurn::default()
        }],
        ..RedactedSession::default()
    };
    store.save(record).await.expect("the record saves");
    std::thread::sleep(std::time::Duration::from_millis(20));
}

#[tokio::test]
async fn without_a_cwd_every_folders_sessions_are_listed_newest_first() {
    let rig = Rig::new("list-every", vec![]);
    let other = rig.root.join("elsewhere");
    std::fs::create_dir(&other).unwrap();
    // The engine runs in another folder than any of these sessions.
    assert_ne!(std::env::current_dir().unwrap(), rig.folder);
    let store = FsSessionStore::new(rig.root.join("sessions"));
    let here = rig.folder.display().to_string();
    let there = other.display().to_string();
    let gone = rig.root.join("removed").display().to_string();
    seed(&store, "seeded-old", Some(here.clone())).await;
    seed(&store, "seeded-gone", Some(gone)).await;
    seed(&store, "seeded-homeless", None).await;
    seed(&store, "seeded-new", Some(there.clone())).await;

    let (_, answers) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        [
            client.call("session/list", json!({})).await,
            client.call("session/list", json!({"cwd": null})).await,
        ]
    })
    .await;
    for answer in answers {
        let rows = answer["result"]["sessions"].as_array().expect("an array");
        let listed: Vec<_> = rows
            .iter()
            .map(|row| (row["sessionId"].clone(), row["cwd"].clone()))
            .collect();
        // A folder that is gone cannot be loaded, so it is not offered.
        assert_eq!(
            listed,
            [
                (json!("seeded-new"), json!(shown(&other))),
                (json!("seeded-old"), json!(shown(&rig.folder))),
            ],
            "{answer}"
        );
        assert_eq!(rows[0]["title"], "question seeded-new", "{answer}");
    }
}

#[tokio::test]
async fn without_a_cwd_the_listing_is_still_the_newest_fifty() {
    let rig = Rig::new("list-every-bound", vec![]);
    let other = rig.root.join("elsewhere");
    std::fs::create_dir(&other).unwrap();
    let store = FsSessionStore::new(rig.root.join("sessions"));
    for number in 0..53 {
        let folder = if number % 2 == 0 { &rig.folder } else { &other };
        let id = format!("seeded-{number:03}");
        seed(&store, &id, Some(folder.display().to_string())).await;
    }
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        client.call("session/list", json!({})).await
    })
    .await;
    let rows = answer["result"]["sessions"].as_array().expect("an array");
    assert_eq!(rows.len(), 50, "{answer}");
    assert_eq!(rows[0]["sessionId"], "seeded-052", "{answer}");
    assert_eq!(rows[49]["sessionId"], "seeded-003", "{answer}");
}
