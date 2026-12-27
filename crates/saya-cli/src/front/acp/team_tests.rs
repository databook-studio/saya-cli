//! Background workers over the protocol: a worker outlives the turn that
//! started it, announces itself as a child session with what it runs on, and
//! its result rides the lead's next prompt. Each profile is a scripted provider
//! on its own loopback endpoint, so a test sees which one a request reached.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};

pub(super) const ASK: &str = "use a helper to find where the tracked file is";

pub(super) struct Team {
    pub(super) lead: Rig,
    pub(super) worker: Scripted,
    pub(super) other: Scripted,
}

pub(super) fn launch(extra: Value) -> Reply {
    let mut arguments = json!({
        "description": "look around",
        "prompt": "find the tracked file",
        "subagent_type": "explore",
        "background": true,
        "profile": "wone",
    });
    if let (Some(into), Some(from)) = (arguments.as_object_mut(), extra.as_object()) {
        into.extend(from.clone());
    }
    Reply::Call {
        name: "helpers",
        arguments,
    }
}

pub(super) fn team(label: &str, lead: Vec<Reply>, worker: Vec<Reply>) -> Team {
    team_with(label, lead, worker, Vec::new())
}

/// The same, with a script for the second profile's provider too.
pub(super) fn team_with(
    label: &str,
    lead: Vec<Reply>,
    worker: Vec<Reply>,
    other: Vec<Reply>,
) -> Team {
    let rig = Rig::new(label, lead);
    let (worker, other) = (
        Scripted::start_with_script(worker),
        Scripted::start_with_script(other),
    );
    rig.write_config(
        "config.toml",
        &format!(
            "[ai]\nprovider = \"openai_compatible\"\nmodel = \"lead-model\"\nbase_url = \"{}\"\n\n\
             [[ai.endpoints]]\nname = \"wone\"\nprovider = \"openai_compatible\"\n\
             model = \"worker-model\"\nbase_url = \"{}\"\ndescription = \"the worker's own model\"\n\n\
             [[ai.endpoints]]\nname = \"wtwo\"\nprovider = \"openai_compatible\"\n\
             model = \"other-model\"\nbase_url = \"{}\"\n",
            rig.provider.endpoint, worker.endpoint, other.endpoint
        ),
    );
    Team {
        lead: rig,
        worker,
        other,
    }
}

pub(super) async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

pub(super) fn say(id: &str) -> Value {
    json!({"sessionId": id, "prompt": [{"type": "text", "text": ASK}]})
}

pub(super) fn announced(client: &Client) -> Vec<Value> {
    client
        .notes
        .iter()
        .filter(|note| note["method"] == "_saya/childSession")
        .map(|note| note["params"].clone())
        .collect()
}

pub(super) async fn until_status(client: &mut Client, status: &str) {
    while !announced(client)
        .iter()
        .any(|note| note["status"] == status)
    {
        client.pump().await;
    }
}

#[tokio::test]
async fn a_worker_outlives_the_turn_and_its_result_rides_the_next_prompt() {
    let t = team(
        "team-life",
        vec![
            launch(json!({})),
            Reply::Text("lead moved on"),
            Reply::Text("lead read it"),
        ],
        vec![Reply::Text("worker found tracked.txt")],
    );
    t.worker.hold_request(0);
    let (_, (first, running, done)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        let first = client.call("session/prompt", say(&id)).await;
        let running = announced(client);
        t.worker.release();
        until_status(client, "done").await;
        let done = announced(client);
        client.call("session/prompt", say(&id)).await;
        (first, running, done)
    })
    .await;
    assert_eq!(first["result"]["stopReason"], "end_turn", "{first}");
    assert_eq!(running.len(), 1, "{running:?}");
    let note = &running[0];
    assert_eq!(note["status"], "running");
    assert_eq!(note["background"], true);
    assert_eq!(note["label"], "look around");
    assert_eq!(note["profile"], "wone");
    assert_eq!(note["provider"], "openai_compatible");
    assert_eq!(note["model"], "worker-model");
    assert_eq!(note["agentType"], "explore");
    assert_eq!(note["skills"], json!([]));
    assert_eq!(note["allowWrite"], false);
    let end = done.last().unwrap();
    assert_eq!(end["status"], "done");
    assert!(
        end["summary"]
            .as_str()
            .unwrap()
            .contains("worker found tracked.txt")
    );
    let bodies = t.lead.provider.bodies();
    let last = bodies.last().unwrap();
    assert!(
        last.contains("[background helper helper-1") && last.contains("worker found tracked.txt"),
        "the next prompt carries the result"
    );
    assert_eq!(t.other.arrived(), 0);
}

#[tokio::test]
async fn cancelling_the_turn_leaves_the_worker_running() {
    let t = team(
        "team-cancel",
        vec![launch(json!({})), Reply::Text("never said")],
        vec![Reply::Text("worker report")],
    );
    t.lead.provider.hold_request(1);
    t.worker.hold_request(0);
    let (_, (ended, mid, after)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        let turn = client.begin("session/prompt", say(&id)).await;
        while announced(client).is_empty() {
            client.pump().await;
        }
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        let ended = client.finish(turn).await;
        t.lead.provider.release();
        let mid = announced(client);
        t.worker.release();
        until_status(client, "done").await;
        (ended, mid, announced(client))
    })
    .await;
    assert_eq!(ended["result"]["stopReason"], "cancelled", "{ended}");
    assert!(mid.iter().all(|n| n["status"] == "running"), "{mid:?}");
    assert_eq!(after.last().unwrap()["status"], "done", "{after:?}");
}

#[tokio::test]
async fn closing_the_session_stops_its_workers() {
    let t = team(
        "team-close",
        vec![launch(json!({})), Reply::Text("lead moved on")],
        vec![Reply::Text("worker report")],
    );
    t.worker.hold_request(0);
    let (_, notes) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        let closed = client.call("session/close", json!({"sessionId": id})).await;
        assert!(closed["result"].is_object(), "{closed}");
        t.worker.release();
        until_status(client, "cancelled").await;
        announced(client)
    })
    .await;
    let last = notes.last().unwrap();
    assert_eq!(last["status"], "cancelled", "{notes:?}");
}

#[tokio::test]
async fn a_writer_outside_git_is_refused_in_one_sentence() {
    let t = team(
        "team-nogit",
        vec![
            launch(json!({"subagent_type": "general", "profile": "wtwo"})),
            Reply::Text("noted"),
        ],
        vec![],
    );
    let (_, (notes, bodies)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        (announced(client), t.lead.provider.bodies())
    })
    .await;
    assert!(notes.iter().all(|n| n["status"] != "done"), "{notes:?}");
    assert!(
        bodies.last().unwrap().contains("needs a Git folder"),
        "the lead is told why: {}",
        serde_json::from_str::<Value>(bodies.last().unwrap()).unwrap()["messages"]
            .as_array()
            .unwrap()
            .iter()
            .skip(1)
            .map(|m| m["content"].to_string())
            .collect::<Vec<_>>()
            .join(" | ")
    );
    assert_eq!(t.other.arrived(), 0, "no worker ever ran");
}

#[path = "team_golden_tests.rs"]
mod team_golden_tests;

#[path = "team_surface_tests.rs"]
mod team_surface_tests;

#[path = "team_review_tests.rs"]
mod team_review_tests;
#[path = "team_spending_tests.rs"]
mod team_spending_tests;

#[path = "team_bypass_tests.rs"]
mod team_bypass_tests;

#[path = "team_message_tests.rs"]
mod team_message_tests;

#[path = "team_seq_tests.rs"]
mod team_seq_tests;

#[path = "approval_worker_tests.rs"]
mod approval_worker_tests;
