//! What a host may rely on in each worker it reads: a `seq` that only rises,
//! the tokens the worker's provider reported, and what a control says.

use serde_json::{Value, json};

use super::super::super::test_client::{Client, run};
use super::{announced, launch, open, say, team, until_status};
use crate::commands::coding::parent_turn_provider::Reply;

fn reader() -> Vec<Reply> {
    vec![
        Reply::FruitlessGrep,
        Reply::Text("found nothing\nOpen issues: none"),
    ]
}

fn lead() -> Vec<Reply> {
    vec![launch(json!({})), Reply::Text("lead moved on")]
}

fn worker_id(client: &Client) -> String {
    announced(client)[0]["childSessionId"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The `{worker}` payloads of the live updates so far.
fn updates(client: &Client) -> Vec<Value> {
    client
        .notes
        .iter()
        .filter(|note| note["method"] == "session/update")
        .filter_map(|note| {
            note["params"]["update"]
                .pointer("/_meta/saya/team/worker")
                .cloned()
        })
        .collect()
}

#[tokio::test]
async fn updates_and_the_list_carry_a_rising_seq() {
    let t = team("team-seq", lead(), reader());
    t.worker.hold_request(0);
    let (_, (running, done, seen)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        let running = client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        t.worker.release();
        until_status(client, "done").await;
        let done = client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        (running, done, updates(client))
    })
    .await;
    let first = running["result"]["workers"][0]["seq"].as_u64().unwrap();
    let last = done["result"]["workers"][0]["seq"].as_u64().unwrap();
    assert!(first > 0 && last > first, "{first} then {last}");
    let seqs: Vec<u64> = seen.iter().map(|w| w["seq"].as_u64().unwrap()).collect();
    assert!(seqs.len() >= 3, "{seqs:?}");
    assert!(seqs.windows(2).all(|pair| pair[0] < pair[1]), "{seqs:?}");
    assert_eq!(seqs.last().copied(), Some(last), "the list agrees");
}

#[tokio::test]
async fn tokens_are_null_until_the_provider_reports_and_then_a_sum() {
    let t = team("team-tokens", lead(), reader());
    t.worker.hold_request(0);
    let (_, (running, done)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        let running = client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        t.worker.release();
        until_status(client, "done").await;
        let done = client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        (running, done)
    })
    .await;
    assert_eq!(running["result"]["workers"][0]["tokens"], Value::Null);
    assert_eq!(
        done["result"]["workers"][0]["tokens"],
        json!({"input": 20, "output": 10})
    );
}

#[tokio::test]
async fn a_pause_answers_with_the_status_now_and_a_cancel_says_cancelled_once() {
    let t = team("team-control-status", lead(), reader());
    t.worker.hold_request(0);
    let (_, (paused, cancelled, seen)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        let worker = worker_id(client);
        let control = |action: &str| json!({"sessionId": id, "workerId": worker, "action": action});
        let paused = client.call("_saya/team/control", control("pause")).await;
        let cancelled = client.call("_saya/team/control", control("cancel")).await;
        t.worker.release();
        until_status(client, "cancelled").await;
        // A round trip, so every update stated before it has been read.
        client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        (paused, cancelled, updates(client))
    })
    .await;
    assert_eq!(paused["result"]["status"], "running");
    assert_eq!(cancelled["result"]["status"], "cancelled");
    let said: Vec<&str> = seen.iter().filter_map(|w| w["status"].as_str()).collect();
    assert_eq!(
        said.iter().filter(|s| **s == "cancelled").count(),
        1,
        "{said:?}"
    );
    assert!(!said.contains(&"paused"), "{said:?}");
}
