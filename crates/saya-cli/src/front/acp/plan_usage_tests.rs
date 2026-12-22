//! The plan and usage updates: sent when Saya holds the data (the session's
//! task list, the provider's reported token counts), and never invented.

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

fn updates<'a>(notes: &'a [Value], kind: &str) -> Vec<&'a Value> {
    notes
        .iter()
        .map(|note| &note["params"]["update"])
        .filter(|update| update["sessionUpdate"] == kind)
        .collect()
}

#[tokio::test]
async fn a_checklist_the_model_writes_is_sent_as_a_plan() {
    let rig = Rig::new(
        "plan",
        vec![
            Reply::Call {
                name: "checklist",
                arguments: json!({"tasks": [
                    {"title": "read the parser", "status": "done"},
                    {"title": "fix the bug", "status": "in_progress"},
                    {"title": "add a test", "status": "pending"},
                ]}),
            },
            Reply::Text("planned"),
        ],
    );
    let (_, notes) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id, "plan it")).await;
        client.notes.clone()
    })
    .await;
    let plans = updates(&notes, "plan");
    assert!(!plans.is_empty(), "no plan update in {notes:?}");
    let entries = plans.last().unwrap()["entries"].as_array().unwrap();
    let rows: Vec<(&str, &str)> = entries
        .iter()
        .map(|e| {
            (
                e["content"].as_str().unwrap(),
                e["status"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("read the parser", "completed"),
            ("fix the bug", "in_progress"),
            ("add a test", "pending"),
        ]
    );
    assert!(entries.iter().all(|e| e["priority"] == "medium"));
}

#[tokio::test]
async fn a_turn_with_no_checklist_sends_no_plan() {
    let rig = Rig::new("no-plan", vec![Reply::Text("fine")]);
    let (_, notes) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id, "hi")).await;
        client.notes.clone()
    })
    .await;
    assert!(updates(&notes, "plan").is_empty(), "{notes:?}");
}

#[tokio::test]
async fn the_providers_token_counts_are_sent_as_a_usage_update() {
    let rig = Rig::new("usage", vec![Reply::Text("fine")]);
    let (_, notes) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id, "hi")).await;
        client.notes.clone()
    })
    .await;
    let usage = updates(&notes, "usage_update");
    assert!(!usage.is_empty(), "no usage update in {notes:?}");
    let last = usage.last().unwrap();
    assert_eq!(last["used"], 10, "{last}");
    assert_eq!(last["size"], 128_000, "{last}");
    assert!(last.get("cost").is_none(), "no cost is invented: {last}");
}

#[tokio::test]
async fn the_prompt_result_carries_the_turns_measured_usage() {
    let rig = Rig::new("turn-usage", vec![Reply::Text("fine")]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id, "hi")).await
    })
    .await;
    let usage = &answer["result"]["_meta"]["saya"]["turnUsage"];
    assert_eq!(usage["inputTokens"], 10, "{answer}");
    assert_eq!(usage["outputTokens"], 5, "{answer}");
    assert!(usage.get("cost").is_none(), "no cost is invented: {answer}");
}

#[tokio::test]
async fn a_turn_that_reported_nothing_carries_no_usage() {
    let rig = Rig::new("turn-usage-none", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id, "/help")).await
    })
    .await;
    assert!(answer["result"].get("_meta").is_none(), "{answer}");
}
