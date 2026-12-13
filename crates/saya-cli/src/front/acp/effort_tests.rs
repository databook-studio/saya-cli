//! The `effort` config option: reasoning effort as a `thought_level` select,
//! offered only for a model the catalogue says exposes the control, and
//! carried by the session's next request once chosen.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

const EFFORT_MODEL: &str = "gpt-5";

async fn open(client: &mut Client, rig: &Rig) -> (String, Value) {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
    (id, opened)
}

fn find<'a>(options: &'a Value, id: &str) -> Option<&'a Value> {
    options.as_array()?.iter().find(|option| option["id"] == id)
}

async fn set(client: &mut Client, id: &str, option: &str, value: &str) -> Value {
    let params = json!({"sessionId": id, "configId": option, "value": value});
    client.call("session/set_config_option", params).await
}

#[tokio::test]
async fn effort_is_offered_only_for_a_model_that_exposes_it() {
    let rig = Rig::new("effort-offer", vec![]);
    let (_, (before, after)) = run(rig.settings("coding"), async |client| {
        let (id, opened) = open(client, &rig).await;
        let after = set(client, &id, "model", EFFORT_MODEL).await;
        (opened, after)
    })
    .await;
    assert!(
        find(&before["result"]["configOptions"], "effort").is_none(),
        "{before}"
    );
    let effort = find(&after["result"]["configOptions"], "effort")
        .unwrap_or_else(|| panic!("no effort option: {after}"));
    assert_eq!(effort["category"], "thought_level");
    assert_eq!(effort["type"], "select");
    assert_eq!(effort["currentValue"], "adaptive");
    let values: Vec<&str> = effort["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["value"].as_str().unwrap())
        .collect();
    assert_eq!(values, ["adaptive", "low", "medium", "high"]);
}

#[tokio::test]
async fn a_chosen_effort_is_announced_and_rides_the_next_request() {
    let rig = Rig::new("effort-ride", vec![Reply::Text("thought hard")]);
    let (_, (answer, tags)) = run(rig.settings("coding"), async |client| {
        let (id, _) = open(client, &rig).await;
        set(client, &id, "model", EFFORT_MODEL).await;
        let answer = set(client, &id, "effort", "high").await;
        client.notes_until(2).await;
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "hi"}]});
        client.call("session/prompt", prompt).await;
        let tags: Vec<String> = client
            .notes
            .iter()
            .filter_map(|n| n["params"]["update"]["sessionUpdate"].as_str())
            .map(str::to_owned)
            .collect();
        (answer, tags)
    })
    .await;
    let effort = find(&answer["result"]["configOptions"], "effort").unwrap();
    assert_eq!(effort["currentValue"], "high", "{answer}");
    assert!(tags.iter().any(|t| t == "config_option_update"), "{tags:?}");
    let bodies = rig.provider.bodies();
    let last = bodies.last().expect("a request");
    assert!(last.contains("\"reasoning_effort\":\"high\""), "{last}");
}

#[tokio::test]
async fn an_unsupported_model_or_value_is_invalid_params() {
    let rig = Rig::new("effort-refuse", vec![]);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        let (id, _) = open(client, &rig).await;
        let mut answers = vec![set(client, &id, "effort", "high").await];
        set(client, &id, "model", EFFORT_MODEL).await;
        answers.push(set(client, &id, "effort", "extreme").await);
        answers.push(set(client, &id, "effort", "minimal").await);
        answers
    })
    .await;
    for answer in &answers {
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
    }
    assert!(
        answers[0]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("effort"),
        "{}",
        answers[0]
    );
}
