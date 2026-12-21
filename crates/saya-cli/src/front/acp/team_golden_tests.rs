//! Recorded transcripts of round 8 (teams): a background worker across turns, a
//! worker on a second profile with a skill, and a writer refused outside Git.
//! The endpoints are scripted providers on loopback, so the frames name
//! profiles and models, never an address.

use serde_json::{Value, json};

use super::super::super::test_client::run;
use super::super::super::transcript_tests::{
    Keep, check, normalised_keeping, without_database_capabilities,
};
use super::{Team, announced, open, say, team, until_status};
use crate::commands::coding::parent_turn_provider::Reply;

fn launch(extra: Value) -> Reply {
    let mut arguments = json!({
        "description": "look around",
        "prompt": "find the tracked file",
        "subagent_type": "explore",
        "background": true,
        "profile": "wone",
    });
    arguments
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    Reply::Call {
        name: "helpers",
        arguments,
    }
}

/// Time is not part of a transcript: a worker's elapsed time and a message's
/// moment are fixed, wherever they appear.
pub(super) fn timeless(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map.iter_mut() {
                match key.as_str() {
                    "elapsedMs" => *inner = json!(0),
                    "at" => *inner = json!("<at>"),
                    _ => timeless(inner),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(timeless),
        _ => {}
    }
}

pub(super) fn recorded(
    client: &super::super::super::test_client::Client,
    id: &str,
    t: &Team,
) -> Value {
    let keep = Keep {
        extensions: true,
        choices: true,
        engine_state: true,
        ..Keep::default()
    };
    let mut text = normalised_keeping(client, id, &t.lead.folder, keep).to_string();
    for child in announced(client) {
        let child = child["childSessionId"].as_str().unwrap().to_owned();
        text = text.replace(&child, "<worker>");
    }
    let mut transcript = without_database_capabilities(serde_json::from_str(&text).unwrap());
    timeless(&mut transcript);
    transcript
}

#[tokio::test]
async fn background_worker_transcript_is_stable() {
    let t = team(
        "r8-life",
        vec![
            launch(json!({})),
            Reply::Text("lead moved on"),
            Reply::Text("lead read it"),
        ],
        vec![Reply::Text("worker found tracked.txt")],
    );
    t.worker.hold_request(0);
    let (_, transcript) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        t.worker.release();
        until_status(client, "done").await;
        client.call("session/prompt", say(&id)).await;
        recorded(client, &id, &t)
    })
    .await;
    check("r8_team_background", &transcript);
}

#[tokio::test]
async fn second_profile_worker_transcript_is_stable() {
    let t = team(
        "r8-profile",
        vec![
            launch(json!({"profile": "wtwo", "skills": ["review"]})),
            Reply::Text("lead moved on"),
        ],
        vec![],
    );
    t.lead
        .write_config_skill("review", "Check every changed line.");
    // The worker's frames and the lead's are two streams; holding the worker
    // until the lead's prompt has returned fixes where they meet.
    t.worker.hold_request(0);
    let (_, transcript) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        t.worker.release();
        until_status(client, "done").await;
        recorded(client, &id, &t)
    })
    .await;
    check("r8_team_profile", &transcript);
}

#[tokio::test]
async fn writer_outside_git_transcript_is_stable() {
    let t = team(
        "r8-nogit",
        vec![
            launch(json!({"subagent_type": "general", "profile": "wtwo"})),
            Reply::Text("noted"),
        ],
        vec![],
    );
    let (_, transcript) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        recorded(client, &id, &t)
    })
    .await;
    check("r8_team_writer_refused", &transcript);
}
