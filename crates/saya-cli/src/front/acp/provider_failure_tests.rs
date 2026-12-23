//! What a client is told when the provider fails: its own sentence and reason
//! for each failure, and one line before every retry wait.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::fixture::Rig;
use super::server::Settings;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

/// A rig whose provider retries on `delays`, in milliseconds.
struct Retrying {
    rig: Rig,
    delays: Vec<u64>,
}

impl Retrying {
    fn settings(&self) -> Settings {
        let mut settings = self.rig.settings("coding");
        let (load, delays) = (settings.runtime.clone(), self.delays.clone());
        settings.runtime = Arc::new(move |cwd| {
            let mut runtime = load(cwd)?;
            runtime.resolved.ai.retry_delays_ms = delays.clone();
            Ok(runtime)
        });
        settings
    }
}

fn rig(label: &str, delays: &[u64], script: Vec<Reply>) -> Retrying {
    Retrying {
        rig: Rig::new(label, script),
        delays: delays.to_vec(),
    }
}

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn prompt(id: &str) -> Value {
    json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]})
}

fn thoughts(client: &Client) -> Vec<String> {
    client
        .notes
        .iter()
        .map(|note| &note["params"]["update"])
        .filter(|update| update["sessionUpdate"] == "agent_thought_chunk")
        .map(|update| update["content"]["text"].as_str().unwrap().to_owned())
        .collect()
}

/// The answer to one prompt and the thought chunks sent before it.
async fn turn(retrying: &Retrying) -> (Value, Vec<String>) {
    let (_, seen) = run(retrying.settings(), async |client| {
        let id = open(client, &retrying.rig).await;
        let answer = client.call("session/prompt", prompt(&id)).await;
        (answer, thoughts(client))
    })
    .await;
    seen
}

#[tokio::test]
async fn each_refusal_has_its_own_sentence_and_reason() {
    let body = r#"{"error":{"message":"Incorrect API key sk-abc123SECRETKEYVALUE99"}}"#;
    let long = r#"{"error":{"message":"maximum context length is 1000 tokens","code":"context_length_exceeded"}}"#;
    for (reply, reason, says) in [
        (Reply::Refused(401, body), "key_rejected", "check the key"),
        (Reply::Status(402), "no_credit", "no credit left"),
        (Reply::Status(403), "access_denied", "denied access"),
        (
            Reply::Status(404),
            "model_unavailable",
            "model is not available",
        ),
        (Reply::Refused(400, long), "context_too_long", "/compact"),
        (
            Reply::Status(400),
            "request_rejected",
            "rejected the request",
        ),
        (Reply::HangUp, "unreachable", "could not reach the provider"),
    ] {
        let rig = rig(&format!("fail-{reason}"), &[], vec![reply]);
        let (answer, _) = turn(&rig).await;
        let error = &answer["error"];
        let message = error["message"].as_str().unwrap_or_default();
        assert_eq!(
            error["data"],
            json!({"reason": reason, "messageId": "msg-1"}),
            "{answer}"
        );
        assert!(message.contains(says), "{reason}: {message}");
        let unreachable = reason == "unreachable";
        assert_eq!(
            message.contains("could not reach"),
            unreachable,
            "{message}"
        );
        for never in ["doctor", "saya ", "SECRET", "127.0.0.1", "tokens"] {
            assert!(!message.contains(never), "{reason}: {message}");
        }
    }
}

#[tokio::test]
async fn a_rate_limit_says_each_wait_then_names_itself() {
    let rig = rig(
        "fail-429",
        &[10, 10],
        (0..20).map(|_| Reply::Status(429)).collect(),
    );
    let (answer, thoughts) = turn(&rig).await;
    assert_eq!(
        answer["error"]["data"],
        json!({"reason": "rate_limited", "messageId": "msg-1"}),
        "{answer}"
    );
    assert_eq!(
        answer["error"]["message"],
        "the provider is still rate limiting — wait a little, then send again"
    );
    assert_eq!(
        thoughts[..2],
        [
            "the provider is rate limiting; trying again in 1 s (1 of 2)\n",
            "the provider is rate limiting; trying again in 1 s (2 of 2)\n",
        ],
        "{thoughts:?}"
    );
}

#[tokio::test]
async fn every_retried_failure_says_its_own_line_before_the_answer() {
    for (label, reply, reason) in [
        ("503", Reply::Status(503), "the provider had an error"),
        (
            "hangup",
            Reply::HangUp,
            "the connection to the provider failed",
        ),
        ("dropped", Reply::Dropped, "the reply was interrupted"),
    ] {
        let delays: &[u64] = if label == "503" { &[10] } else { &[10, 10] };
        let rig = rig(
            &format!("fail-retry-{label}"),
            delays,
            vec![reply, Reply::Text("done")],
        );
        let (answer, thoughts) = turn(&rig).await;
        assert_eq!(
            answer["result"]["stopReason"], "end_turn",
            "{label}: {answer}"
        );
        let of = if label == "503" { 1 } else { 2 };
        assert_eq!(
            thoughts,
            [format!("{reason}; trying again in 1 s (1 of {of})\n")],
            "{label}"
        );
        assert!(thoughts[0].chars().count() <= 200);
    }
}

#[tokio::test]
async fn a_server_error_that_stays_is_the_providers() {
    let rig = rig(
        "fail-500",
        &[10],
        (0..8).map(|_| Reply::Status(500)).collect(),
    );
    let (answer, _) = turn(&rig).await;
    assert_eq!(
        answer["error"]["data"],
        json!({"reason": "provider_error", "messageId": "msg-1"}),
        "{answer}"
    );
}

#[tokio::test]
async fn a_cancel_ends_a_retry_wait_at_once() {
    let rig = rig("fail-cancel", &[30000], vec![Reply::Status(429)]);
    let (_, (answer, took)) = run(rig.settings(), async |client| {
        let id = open(client, &rig.rig).await;
        let running = client.begin("session/prompt", prompt(&id)).await;
        while thoughts(client).is_empty() {
            client.pump().await;
        }
        let asked = Instant::now();
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        let answer = client.finish(running).await;
        (answer, asked.elapsed())
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "cancelled", "{answer}");
    assert!(took < Duration::from_secs(5), "{took:?}");
}

/// The default schedule is long enough for transport and turn retries to pass
/// the cap on sends; the failure is still the rate limit.
#[tokio::test]
async fn a_rate_limit_that_outlasts_every_send_is_still_a_rate_limit() {
    let delays = &[1; 8];
    let rig = rig(
        "fail-429-cap",
        delays,
        (0..40).map(|_| Reply::Status(429)).collect(),
    );
    let (answer, _) = turn(&rig).await;
    assert_eq!(
        answer["error"]["data"],
        json!({"reason": "rate_limited", "messageId": "msg-1"}),
        "{answer}"
    );
}
