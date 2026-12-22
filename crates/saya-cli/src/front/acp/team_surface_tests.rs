//! The team over the protocol: list, messages, send, control, the live
//! updates and the capability, against scripted workers on loopback.

use serde_json::{Value, json};

use super::super::super::fixture::Rig;
use super::super::super::test_client::{Client, run};
use super::{announced, launch, open, say, team, until_status};
use crate::commands::coding::parent_turn_provider::Reply;

/// The child session id the first worker was announced as.
fn worker_id(client: &Client) -> String {
    announced(client)[0]["childSessionId"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn reader() -> Vec<Reply> {
    vec![
        Reply::FruitlessGrep,
        Reply::Text("found nothing\nOpen issues: none"),
    ]
}

fn lead() -> Vec<Reply> {
    vec![launch(json!({})), Reply::Text("lead moved on")]
}

/// The `_meta.saya.team` payloads of the session updates so far.
fn live(client: &Client) -> Vec<Value> {
    client
        .notes
        .iter()
        .filter(|note| note["method"] == "session/update")
        .filter_map(|note| {
            note["params"]["update"]
                .pointer("/_meta/saya/team")
                .cloned()
        })
        .collect()
}

#[tokio::test]
async fn the_capability_says_version_two_and_the_resolved_background_cap() {
    let rig = Rig::new("team-cap", vec![]);
    rig.write_config("config.toml", "[agents]\nmax_background = 2\n");
    let (_, init) = run(rig.settings("coding"), async |client| {
        client.initialize().await
    })
    .await;
    assert_eq!(
        init["result"]["agentCapabilities"]["_meta"]["saya"]["team"],
        json!({"version": 2, "maxBackground": 2, "maxMessages": 32, "maxMessageBytes": 2048})
    );
}

#[tokio::test]
async fn the_list_names_each_worker_with_what_it_runs_on_and_keeps_the_finished() {
    let t = team("team-list", lead(), reader());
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
        (running, (done, worker_id(client)).0)
    })
    .await;
    let worker = &running["result"]["workers"][0];
    assert_eq!(worker["label"], "look around");
    assert_eq!(worker["profile"], "wone");
    assert_eq!(worker["provider"], "openai_compatible");
    assert_eq!(worker["model"], "worker-model");
    assert_eq!(worker["agentType"], "explore");
    assert_eq!(worker["skills"], json!([]));
    assert_eq!(worker["allowWrite"], false);
    assert_eq!(worker["background"], true);
    assert_eq!(worker["status"], "running");
    assert_eq!(worker["files"], json!([]));
    assert!(worker["elapsedMs"].is_u64(), "{worker}");
    assert_eq!(worker["tokens"], Value::Null);
    assert_eq!(worker["hasChanges"], false);
    assert_eq!(done["result"]["workers"][0]["status"], "done");
    assert_eq!(done["result"]["workers"][0]["id"], worker["id"]);
}

#[tokio::test]
async fn the_worker_id_is_the_child_session_id() {
    let t = team("team-ids", lead(), reader());
    t.worker.hold_request(0);
    let (_, (listed, child)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        let listed = client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        let child = worker_id(client);
        t.worker.release();
        until_status(client, "done").await;
        (listed, child)
    })
    .await;
    assert_eq!(listed["result"]["workers"][0]["id"], child.as_str());
}

#[tokio::test]
async fn the_person_sends_a_worker_a_message_and_the_log_names_both() {
    let t = team("team-send", lead(), reader());
    t.worker.hold_request(0);
    let (_, (sent, log, refused)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        let worker = worker_id(client);
        let params = json!({"sessionId": id, "workerId": worker, "text": "also check the docs"});
        let sent = client.call("_saya/team/send", params).await;
        let log = client
            .call("_saya/team/messages", json!({"sessionId": id}))
            .await;
        t.worker.release();
        until_status(client, "done").await;
        let late = json!({"sessionId": id, "workerId": worker, "text": "too late"});
        let refused = client.call("_saya/team/send", late).await;
        (sent, (log, worker), refused).clone_parts()
    })
    .await;
    assert_eq!(sent["result"], json!({"queued": true}));
    let message = &log.0["result"]["messages"][0];
    assert_eq!(message["from"], "user");
    assert_eq!(message["to"], log.1.as_str());
    assert_eq!(message["text"], "also check the docs");
    assert!(message["id"].is_string() && message["at"].is_string());
    assert!(
        t.worker
            .bodies()
            .last()
            .unwrap()
            .contains("From the user: also check the docs")
    );
    assert_eq!(refused["error"]["code"], -32002);
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("has finished"),
        "{refused}"
    );
}

trait Parts {
    fn clone_parts(self) -> (Value, (Value, String), Value);
}
impl Parts for (Value, (Value, String), Value) {
    fn clone_parts(self) -> Self {
        self
    }
}

#[tokio::test]
async fn a_message_too_long_or_for_nobody_is_refused() {
    let t = team("team-refuse", lead(), reader());
    t.worker.hold_request(0);
    let (_, (long, nobody, missing)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        let worker = worker_id(client);
        let long = json!({"sessionId": id, "workerId": worker, "text": "x".repeat(2049)});
        let long = client.call("_saya/team/send", long).await;
        let nobody = json!({"sessionId": id, "workerId": "ghost", "text": "hi"});
        let nobody = client.call("_saya/team/send", nobody).await;
        let missing = client
            .call("_saya/team/send", json!({"sessionId": id}))
            .await;
        t.worker.release();
        until_status(client, "done").await;
        (long, nobody, missing)
    })
    .await;
    assert_eq!(long["error"]["code"], -32602, "{long}");
    assert_eq!(nobody["error"]["code"], -32002, "{nobody}");
    assert!(
        nobody["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no worker named ghost")
    );
    assert_eq!(missing["error"]["code"], -32602, "{missing}");
}

#[tokio::test]
async fn pause_resume_and_cancel_move_the_worker() {
    let t = team("team-control", lead(), reader());
    t.worker.hold_request(0);
    let (_, (paused, resumed, cancelled, again, unknown)) =
        run(t.lead.settings("coding"), async |client| {
            let id = open(client, &t.lead).await;
            client.call("session/prompt", say(&id)).await;
            let worker = worker_id(client);
            let act = |action: &str| json!({"sessionId": id, "workerId": worker, "action": action});
            let paused = client.call("_saya/team/control", act("pause")).await;
            let resumed = client.call("_saya/team/control", act("resume")).await;
            let cancelled = client.call("_saya/team/control", act("cancel")).await;
            t.worker.release();
            until_status(client, "cancelled").await;
            let again = client.call("_saya/team/control", act("cancel")).await;
            let unknown = client.call("_saya/team/control", act("dance")).await;
            (paused, resumed, cancelled, again, unknown)
        })
        .await;
    assert_eq!(
        paused["result"],
        json!({"status": "running"}),
        "a pause is held at the worker's next boundary, not at once"
    );
    assert_eq!(resumed["result"], json!({"status": "running"}));
    assert_eq!(cancelled["result"], json!({"status": "cancelled"}));
    assert_eq!(again["error"]["code"], -32002, "{again}");
    assert_eq!(unknown["error"]["code"], -32602, "{unknown}");
}

#[tokio::test]
async fn every_change_and_message_is_a_live_update() {
    let t = team("team-live", lead(), reader());
    t.worker.hold_request(0);
    let (_, (events, child)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        let worker = worker_id(client);
        let params = json!({"sessionId": id, "workerId": worker, "text": "hello"});
        client.call("_saya/team/send", params).await;
        t.worker.release();
        until_status(client, "done").await;
        client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        (live(client), worker)
    })
    .await;
    let workers: Vec<&Value> = events.iter().filter_map(|e| e.get("worker")).collect();
    assert!(workers.len() >= 2, "{events:?}");
    assert_eq!(workers[0]["status"], "running");
    assert_eq!(workers[0]["id"], child.as_str());
    assert_eq!(workers.last().unwrap()["status"], "done");
    let messages: Vec<&Value> = events.iter().filter_map(|e| e.get("message")).collect();
    assert_eq!(messages.len(), 1, "{events:?}");
    assert_eq!(messages[0]["to"], child.as_str());
}

#[tokio::test]
async fn a_session_with_no_worker_never_names_a_team_tool() {
    let t = team(
        "team-quiet",
        vec![Reply::Text("nothing to hand out")],
        vec![],
    );
    let (_, bodies) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        t.lead.provider.bodies()
    })
    .await;
    assert!(!bodies.is_empty());
    for body in &bodies {
        assert!(
            !body.contains("team_status") && !body.contains("team_send"),
            "{body}"
        );
    }
}

#[tokio::test]
async fn the_lead_is_offered_the_team_tools_once_a_worker_lives() {
    let t = team("team-offered", lead(), reader());
    t.worker.hold_request(0);
    let (_, bodies) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        t.lead.provider.bodies()
    })
    .await;
    assert!(!bodies[0].contains("team_send"), "no worker yet");
    assert!(bodies[1].contains("team_send") && bodies[1].contains("team_control"));
    t.worker.release();
}
