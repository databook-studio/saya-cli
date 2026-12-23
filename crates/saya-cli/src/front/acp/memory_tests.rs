//! `sessionDetails.memory` and `_saya/memory/{add,forget}`: the choices that
//! apply to the session's folder, bounded, and how a host changes them.

use saya_store::{MemoryFile, MemoryScope};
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

fn file(rig: &Rig) -> MemoryFile {
    MemoryFile::beside(&rig.root.join("state.sqlite3"))
}

/// Stores `texts` as the rig folder's choices; their ids.
fn remember(rig: &Rig, texts: &[String]) -> Vec<String> {
    let scope = crate::memory::project_scope(&rig.folder);
    texts
        .iter()
        .map(|text| {
            let added = file(rig).add(&scope, text, None).expect("it is stored");
            added.item.id.as_str().to_owned()
        })
        .collect()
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
    );
    let (_, memory) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        memory(client, &id).await
    })
    .await;
    assert_eq!(
        memory["items"],
        json!([
            {"id": ids[0], "text": "Prefer tabs.", "scope": "project"},
            {"id": ids[1], "text": "Run tests first.", "scope": "project"}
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
    remember(&rig, &texts);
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
    let ids = remember(&rig, &["keep".to_owned(), "drop".to_owned()]);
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
    assert_eq!(
        after["items"],
        json!([{"id": ids[0], "text": "keep", "scope": "project"}])
    );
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

#[tokio::test]
async fn a_host_adds_to_either_scope_and_reads_where_the_file_is() {
    let rig = Rig::new("mem-add", vec![]);
    let (_, (added, again, bad, memory, gone)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let params = json!({"sessionId": id, "text": "use pnpm"});
        let added = client.call("_saya/memory/add", params.clone()).await;
        let again = client.call("_saya/memory/add", params).await;
        let bad = client
            .call(
                "_saya/memory/add",
                json!({"sessionId": id, "text": "api_key=abc123"}),
            )
            .await;
        let everywhere = client
            .call(
                "_saya/memory/add",
                json!({"sessionId": id, "text": "British spelling", "everywhere": true}),
            )
            .await;
        let listed = memory(client, &id).await;
        let gone = client
            .call(
                "_saya/memory/forget",
                json!({"sessionId": id, "id": everywhere["result"]["item"]["id"]}),
            )
            .await;
        (added, again, bad, listed, gone)
    })
    .await;
    assert_eq!(added["result"]["added"], true, "{added}");
    assert_eq!(added["result"]["item"]["scope"], "project", "{added}");
    assert_eq!(again["result"]["added"], false, "{again}");
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
    let texts: Vec<&str> = memory["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["British spelling", "use pnpm"], "{memory}");
    assert_eq!(memory["items"][0]["scope"], "everywhere", "{memory}");
    assert_eq!(memory["choices"], true, "{memory}");
    assert_eq!(
        memory["file"].as_str(),
        file(&rig).path().to_str(),
        "{memory}"
    );
    assert_eq!(gone["result"], json!({"forgotten": true}), "{gone}");
    let held = file(&rig).items().unwrap();
    assert!(
        held.iter()
            .all(|item| item.scope != MemoryScope::Everywhere),
        "{held:?}"
    );
}
