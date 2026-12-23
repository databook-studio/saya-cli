//! `_saya/sessions/search`: saved chats found by their words, in every folder.

use std::path::Path;

use saya_store::{FsSessionStore, RedactedSession, RedactedTurn, SessionStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};

async fn save(
    rig: &Rig,
    id: &str,
    folder: &Path,
    user: &str,
    assistant: &str,
    title: Option<&str>,
) {
    FsSessionStore::new(rig.root.join("sessions"))
        .save(RedactedSession {
            id: id.into(),
            workspace_root: Some(folder.display().to_string()),
            title: title.map(str::to_owned),
            turns: vec![RedactedTurn {
                user: user.into(),
                assistant: assistant.into(),
                ..RedactedTurn::default()
            }],
            ..RedactedSession::default()
        })
        .await
        .unwrap();
    // Listing order is by modification time.
    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
}

async fn search(client: &mut Client, params: Value) -> Value {
    client.initialize().await;
    client.call("_saya/sessions/search", params).await
}

fn ids(answer: &Value) -> Vec<&str> {
    answer["result"]["hits"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|hit| hit["sessionId"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn words_are_found_in_both_sides_and_titles_across_folders() {
    let rig = Rig::new("search", vec![]);
    let other = rig.root.join("other");
    std::fs::create_dir(&other).unwrap();
    let long = format!("{}the Parser broke{}", "a ".repeat(200), " b".repeat(200));
    save(&rig, "asked", &rig.folder, "fix the PARSER", "done", None).await;
    save(&rig, "answered", &other, "why", &long, None).await;
    save(
        &rig,
        "named",
        &rig.folder,
        "hello",
        "hi",
        Some("Parser work"),
    )
    .await;
    save(&rig, "unrelated", &rig.folder, "hello", "hi", None).await;
    save(&rig, "gone", &rig.root.join("missing"), "parser", "x", None).await;
    let (_, answer) = run(rig.settings("coding"), async |client| {
        search(client, json!({"query": "parser"})).await
    })
    .await;
    assert_eq!(ids(&answer), ["named", "answered", "asked"], "{answer}");
    assert_eq!(answer["result"]["truncated"], false);
    let hits = answer["result"]["hits"].as_array().unwrap();
    assert_eq!(hits[0]["title"], "Parser work");
    assert_eq!(hits[0]["cwd"], rig.folder.display().to_string());
    assert!(hits[0]["updatedAt"].is_string());
    let snippet = hits[1]["snippet"].as_str().unwrap();
    assert!(snippet.contains("the Parser broke"), "{snippet}");
    assert!(snippet.chars().count() <= 160, "{snippet}");
    assert_eq!(hits[2]["snippet"], "fix the PARSER");
}

#[tokio::test]
async fn the_limit_cuts_the_newest_and_says_so() {
    let rig = Rig::new("search-limit", vec![]);
    for id in ["one", "two", "three"] {
        save(&rig, id, &rig.folder, "needle", "x", None).await;
    }
    let (_, answer) = run(rig.settings("coding"), async |client| {
        search(client, json!({"query": "needle", "limit": 2})).await
    })
    .await;
    assert_eq!(ids(&answer), ["three", "two"]);
    assert_eq!(answer["result"]["truncated"], true);
}

#[tokio::test]
async fn a_query_out_of_bounds_is_refused() {
    let rig = Rig::new("search-bounds", vec![]);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let mut answers = Vec::new();
        for params in [
            json!({"query": "a"}),
            json!({"query": "  b  "}),
            json!({"query": "x".repeat(101)}),
            json!({"limit": 3}),
            json!({"query": "ab", "limit": 0}),
        ] {
            answers.push(client.call("_saya/sessions/search", params).await);
        }
        answers
    })
    .await;
    for answer in answers {
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
    }
}

#[tokio::test]
async fn a_hidden_secret_is_neither_shown_nor_confirmed() {
    let rig = Rig::new("search-secret", vec![]);
    save(
        &rig,
        "keyed",
        &rig.folder,
        "use api_key=sk-live-0123456789abcdef please",
        "ok",
        None,
    )
    .await;
    let (_, (by_secret, by_word)) = run(rig.settings("coding"), async |client| {
        let by_secret = search(client, json!({"query": "sk-live-0123"})).await;
        let by_word = client
            .call("_saya/sessions/search", json!({"query": "please"}))
            .await;
        (by_secret, by_word)
    })
    .await;
    assert!(ids(&by_secret).is_empty(), "{by_secret}");
    assert!(!by_word.to_string().contains("0123456789"), "{by_word}");
}
