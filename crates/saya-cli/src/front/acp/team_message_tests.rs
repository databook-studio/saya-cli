//! Workers, the lead and the person talking, and the team's list and controls,
//! recorded: scripted providers on loopback, one per profile.

use serde_json::{Value, json};

use super::super::super::test_client::{Client, run};
use super::super::super::transcript_tests::{
    Keep, check, normalised_keeping, without_database_capabilities,
};
use super::team_golden_tests::timeless;
use super::{Team, announced, launch, open, say, team_with};
use crate::commands::coding::parent_turn_provider::Reply;

/// The transcript, with the workers' ids, the folder and time replaced.
fn live(client: &Client, id: &str, t: &Team) -> Value {
    let keep = Keep {
        extensions: true,
        choices: true,
        engine_state: true,
        title: true,
        ..Keep::default()
    };
    let mut text = normalised_keeping(client, id, &t.lead.folder, keep).to_string();
    let mut children: Vec<String> = Vec::new();
    for note in announced(client) {
        let child = note["childSessionId"].as_str().unwrap().to_owned();
        if !children.contains(&child) {
            children.push(child);
        }
    }
    for (number, child) in children.iter().enumerate() {
        text = text.replace(child, &format!("<worker-{}>", number + 1));
    }
    let mut transcript = without_database_capabilities(serde_json::from_str(&text).unwrap());
    timeless(&mut transcript);
    transcript
}

fn children(client: &Client) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for note in announced(client) {
        let child = note["childSessionId"].as_str().unwrap().to_owned();
        if !ids.contains(&child) {
            ids.push(child);
        }
    }
    ids
}

fn send(to: &str, text: &str) -> Reply {
    Reply::Call {
        name: "team_send",
        arguments: json!({"to": to, "text": text}),
    }
}

async fn all_done(client: &mut Client, count: usize) {
    while announced(client)
        .iter()
        .filter(|n| n["status"] == "done")
        .count()
        < count
    {
        client.pump().await;
    }
}

#[tokio::test]
async fn workers_talk_to_the_lead_and_to_each_other_and_the_person_to_them() {
    let lead = vec![
        launch(json!({"description": "worker one"})),
        launch(json!({"description": "worker two", "profile": "wtwo"})),
        send("helper-1", "start with the schema"),
        Reply::Text("lead moved on"),
        Reply::Text("lead read the notes"),
    ];
    let one = vec![
        send("helper-2", "api is ready"),
        send("lead", "schema done"),
        Reply::Text("worker one report\nOpen issues: none"),
    ];
    let two = vec![Reply::FruitlessGrep, Reply::Text("worker two report")];
    let t = team_with("r8-messages", lead, one, two);
    t.worker.hold_request(0);
    t.other.hold_request(0);
    let (_, (transcript, listed, finished)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        t.worker.release();
        while !announced(client).iter().any(|n| n["status"] == "done") {
            client.pump().await;
        }
        let two = children(client)[1].clone();
        let to_two = json!({"sessionId": id, "workerId": two, "text": "also write tests"});
        client.call("_saya/team/send", to_two).await;
        t.other.release();
        all_done(client, 2).await;
        let listed = client
            .call("_saya/team/messages", json!({"sessionId": id}))
            .await;
        let one = children(client)[0].clone();
        let late = json!({"sessionId": id, "workerId": one, "text": "too late"});
        let finished = client.call("_saya/team/send", late).await;
        client.call("session/prompt", say(&id)).await;
        (live(client, &id, &t), listed, finished)
    })
    .await;
    let texts: Vec<&str> = listed["result"]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        texts,
        [
            "start with the schema",
            "api is ready",
            "schema done",
            "also write tests"
        ],
        "{listed}"
    );
    assert_eq!(finished["error"]["code"], -32002, "{finished}");
    let one_bodies = t.worker.bodies();
    assert!(
        one_bodies[1].contains("From lead: start with the schema"),
        "worker one reads the lead"
    );
    let two_bodies = t.other.bodies();
    let last = two_bodies.last().unwrap();
    assert!(
        last.contains("From worker one") || last.contains("From helper-1"),
        "worker two reads its peer"
    );
    assert!(last.contains("From the user: also write tests"));
    let lead_last = t.lead.provider.bodies();
    assert!(
        lead_last.last().unwrap().contains("schema done"),
        "the lead reads the note"
    );
    check("r8_team_messages", &transcript);
}

#[tokio::test]
async fn a_refused_send_is_read_by_the_worker_as_a_sentence() {
    let lead = vec![launch(json!({})), Reply::Text("lead moved on")];
    let worker = vec![
        send("helper-9", "anyone there?"),
        Reply::Text("worker report"),
    ];
    let t = team_with("r8-refused", lead, worker, Vec::new());
    let (_, listed) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        all_done(client, 1).await;
        client
            .call("_saya/team/messages", json!({"sessionId": id}))
            .await
    })
    .await;
    assert_eq!(
        listed["result"]["messages"],
        json!([]),
        "a refused send is logged nowhere"
    );
    let bodies = t.worker.bodies();
    assert!(
        bodies.last().unwrap().contains("no worker named helper-9"),
        "the worker reads why"
    );
}

#[tokio::test]
async fn control_transcript_is_stable() {
    let t = team_with(
        "r8-control",
        vec![launch(json!({})), Reply::Text("lead moved on")],
        vec![Reply::Text("worker report")],
        Vec::new(),
    );
    t.worker.hold_request(0);
    let (_, transcript) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        let worker = children(client)[0].clone();
        for action in ["pause", "resume", "cancel"] {
            let params = json!({"sessionId": id, "workerId": worker, "action": action});
            client.call("_saya/team/control", params).await;
        }
        t.worker.release();
        until_cancelled(client).await;
        client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        let again = json!({"sessionId": id, "workerId": worker, "action": "pause"});
        client.call("_saya/team/control", again).await;
        live(client, &id, &t)
    })
    .await;
    check("r8_team_control", &transcript);
}

async fn until_cancelled(client: &mut Client) {
    while !announced(client).iter().any(|n| n["status"] == "cancelled") {
        client.pump().await;
    }
}

#[tokio::test]
async fn list_transcript_is_stable() {
    let lead = vec![
        launch(json!({"subagent_type": "general", "description": "worker one"})),
        launch(json!({"profile": "wtwo", "description": "worker two"})),
        Reply::Text("lead moved on"),
    ];
    let t = team_with(
        "r8-list",
        lead,
        super::team_review_tests::writer_script(),
        vec![Reply::Text("looked")],
    );
    super::team_review_tests::repository(&t.lead.folder);
    t.worker.hold_request(0);
    t.other.hold_request(0);
    let (_, transcript) = run(t.lead.settings("coding"), async |client| {
        client
            .policy
            .push_back(super::super::super::test_client::Perm::Select("allow_once"));
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        // One at a time: two running workers' frames interleave in no fixed order.
        t.other.release();
        all_done(client, 1).await;
        t.worker.release();
        all_done(client, 2).await;
        client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        live(client, &id, &t)
    })
    .await;
    check("r8_team_list", &transcript);
}

#[tokio::test]
async fn review_and_apply_transcript_is_stable() {
    let t = team_with(
        "r8-apply",
        super::team_review_tests::writer_lead(),
        super::team_review_tests::writer_script(),
        Vec::new(),
    );
    super::team_review_tests::repository(&t.lead.folder);
    t.worker.hold_request(0);
    let (_, transcript) = run(t.lead.settings("coding"), async |client| {
        use super::super::super::test_client::Perm::Select;
        client.policy.extend([
            Select("allow_once"),
            Select("reject_once"),
            Select("allow_once"),
        ]);
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        t.worker.release();
        all_done(client, 1).await;
        let params = json!({"sessionId": id, "workerId": children(client)[0]});
        client.call("_saya/team/review", params.clone()).await;
        client.call("_saya/team/apply", params.clone()).await;
        client.call("_saya/team/apply", params).await;
        live(client, &id, &t)
    })
    .await;
    assert_eq!(
        std::fs::read_to_string(t.lead.folder.join("made.txt")).unwrap(),
        "from the worker\n",
        "the second apply, which the person allowed, landed"
    );
    check("r8_team_review_apply", &transcript);
}
