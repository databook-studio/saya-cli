//! `sessionDetails.memory.items` and `_saya/memory/forget`: the project
//! preferences the session's folder holds, bounded, and the one way a host
//! withdraws one.

use saya_store::{ProjectPreferenceStore, SqliteStateStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

/// Stores `texts` as the rig folder's project preferences; their ids.
async fn remember(rig: &Rig, texts: &[String]) -> Vec<String> {
    let store = SqliteStateStore::new(rig.root.join("state.sqlite3"));
    let worktree = crate::commands::preferences::worktree_id_for(&rig.folder).unwrap();
    let mut ids = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let added = store
            .add_project_preference(&worktree, text, 1_000 + index as i64)
            .await
            .expect("the preference is stored");
        ids.push(added.id.as_str().to_owned());
    }
    ids
}

async fn memory(client: &mut Client, id: &str) -> Value {
    let answer = client
        .call("_saya/sessionDetails", json!({"sessionId": id}))
        .await;
    answer["result"]["memory"].clone()
}

#[tokio::test]
async fn the_bounds_are_advertised() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["sessionDetails"];
    assert_eq!(caps["maxMemoryItems"], 50, "{answer}");
    assert_eq!(caps["maxMemoryTextChars"], 200, "{answer}");
}

#[tokio::test]
async fn items_are_listed_with_their_ids_and_text() {
    let rig = Rig::new("mem-list", vec![]);
    let ids = remember(
        &rig,
        &["Prefer tabs.".to_owned(), "Run tests first.".to_owned()],
    )
    .await;
    let (_, memory) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        memory(client, &id).await
    })
    .await;
    assert_eq!(
        memory["items"],
        json!([
            {"id": ids[0], "text": "Prefer tabs."},
            {"id": ids[1], "text": "Run tests first."}
        ]),
        "{memory}"
    );
    assert!(memory["enabled"].is_boolean());
}

#[tokio::test]
async fn a_folder_with_none_lists_an_empty_array() {
    let rig = Rig::new("mem-empty", vec![]);
    let (_, memory) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        memory(client, &id).await
    })
    .await;
    assert_eq!(memory["items"], json!([]), "{memory}");
}

#[tokio::test]
async fn text_is_cut_to_200_characters_and_the_list_to_50_items() {
    let rig = Rig::new("mem-bounds", vec![]);
    let mut texts = vec!["é".repeat(400)];
    texts.extend((1..60).map(|n| format!("note {n}")));
    remember(&rig, &texts).await;
    let (_, memory) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        memory(client, &id).await
    })
    .await;
    let items = memory["items"].as_array().unwrap();
    assert_eq!(items.len(), 50);
    assert_eq!(items[0]["text"].as_str().unwrap().chars().count(), 200);
}

#[tokio::test]
async fn forgetting_withdraws_one_item_and_reports_it() {
    let rig = Rig::new("mem-forget", vec![]);
    let ids = remember(&rig, &["keep".to_owned(), "drop".to_owned()]).await;
    let (_, (gone, again, after)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let params = json!({"sessionId": id, "id": ids[1]});
        let gone = client.call("_saya/memory/forget", params.clone()).await;
        let again = client.call("_saya/memory/forget", params).await;
        (gone, again, memory(client, &id).await)
    })
    .await;
    assert_eq!(gone["result"], json!({"forgotten": true}), "{gone}");
    assert_eq!(again["result"], json!({"forgotten": false}), "{again}");
    assert_eq!(after["items"], json!([{"id": ids[0], "text": "keep"}]));
}

#[tokio::test]
async fn a_bad_id_or_session_is_refused() {
    let rig = Rig::new("mem-bad", vec![]);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        vec![
            client
                .call(
                    "_saya/memory/forget",
                    json!({"sessionId": id, "id": "nope"}),
                )
                .await,
            client
                .call("_saya/memory/forget", json!({"sessionId": id}))
                .await,
            client
                .call(
                    "_saya/memory/forget",
                    json!({"sessionId": "ghost", "id": "pp-x"}),
                )
                .await,
        ]
    })
    .await;
    assert_eq!(answers[0]["error"]["code"], -32602, "{}", answers[0]);
    assert_eq!(answers[1]["error"]["code"], -32602, "{}", answers[1]);
    assert_eq!(answers[2]["error"]["code"], -32002, "{}", answers[2]);
}
