//! Every request about a session is answered while an operation holds it:
//! a compaction, `/clear`, a model switch, a turn's boundary and the write of
//! its record. None may end the process or go unanswered.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::{Value, json};

use super::fixture::Rig;
use super::hold::Holds;
use super::test_client::{Client, Perm, run};
use super::wire::{BUSY, INVALID_PARAMS, RESOURCE_NOT_FOUND};
use crate::commands::coding::parent_turn_provider::Reply;

/// What a request answers while the session is held: a result, or this error.
type Expect = Option<i64>;

fn say(id: &str, text: &str) -> Value {
    json!({"sessionId": id, "prompt": [{"type": "text", "text": text}]})
}

fn requests(rig: &Rig, id: &str, model: &str, op: Op) -> Vec<(&'static str, Value, Expect)> {
    let on = json!({"sessionId": id});
    let job = json!({"jobId": format!("{id}:1")});
    let worker = json!({"sessionId": id, "workerId": "w", "action": "pause", "text": "hi"});
    let option =
        |config: &str, value: &str| json!({"sessionId": id, "configId": config, "value": value});
    let busy = Some(BUSY);
    let missing = Some(RESOURCE_NOT_FOUND);
    // These need the run itself, which a record write does not hold.
    let run = if op == Op::Save { missing } else { busy };
    vec![
        ("session/list", json!({}), None),
        ("_saya/jobs/list", on.clone(), None),
        ("_saya/jobs/output", job.clone(), None),
        ("_saya/jobs/stop", job, None),
        ("_saya/grants/list", on.clone(), None),
        (
            "_saya/grants/remove",
            json!({"sessionId": id, "id": "session:none"}),
            None,
        ),
        ("_saya/sessionDetails", on.clone(), None),
        (
            "_saya/memory/forget",
            json!({"sessionId": id, "id": "nope"}),
            Some(INVALID_PARAMS),
        ),
        ("_saya/team/list", on.clone(), None),
        ("_saya/team/messages", on.clone(), None),
        ("_saya/team/send", worker.clone(), missing),
        ("_saya/team/control", worker.clone(), run),
        ("_saya/team/review", worker.clone(), run),
        ("_saya/team/apply", worker, run),
        ("_saya/session/phaseModels", on.clone(), None),
        (
            "_saya/session/setPhaseModel",
            json!({"sessionId": id, "phase": "plan"}),
            busy,
        ),
        ("_saya/session/escalate", on.clone(), busy),
        ("_saya/session/review", on.clone(), missing),
        (
            "_saya/mcp/setEnabled",
            json!({"sessionId": id, "name": "no", "enabled": false}),
            Some(INVALID_PARAMS),
        ),
        (
            "session/set_mode",
            json!({"sessionId": id, "modeId": "ask"}),
            None,
        ),
        ("session/set_config_option", option("mode", "ask"), None),
        ("session/set_config_option", option("model", model), busy),
        ("session/prompt", say(id, "second"), busy),
        (
            "_saya/rewind",
            json!({"sessionId": id, "scope": "files", "messageId": "m1"}),
            busy,
        ),
        ("_saya/forkSession", on, busy),
        (
            "session/load",
            json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []}),
            Some(INVALID_PARAMS),
        ),
    ]
}

async fn call(client: &mut Client, method: &str, params: Value) -> Value {
    tokio::time::timeout(Duration::from_secs(20), client.call(method, params))
        .await
        .unwrap_or_else(|_| panic!("{method} was never answered"))
}

/// The operation under test.
#[derive(Clone, Copy, PartialEq)]
enum Op {
    Compact,
    Clear,
    ModelSwitch,
    Boundary,
    Save,
}

/// Opens a session with a finished background job and a session grant, holds
/// `op` part-way, and asks everything.
async fn while_held(label: &str, op: Op) {
    let background = Reply::Call {
        name: "shell",
        arguments: json!({"command": "echo job-output", "run_in_background": true}),
    };
    let script = vec![background, Reply::Text("started"), Reply::Text("held turn")];
    let rig = Rig::new(label, script);
    let holds = Arc::new(Holds::default());
    let mut settings = rig.settings("coding");
    settings.holds = Some(Arc::clone(&holds));
    run(settings, async |client| {
        client.initialize().await;
        let opened = call(
            client,
            "session/new",
            json!({"cwd": rig.folder, "mcpServers": []}),
        )
        .await;
        let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        let model = other_model(&opened["result"]["configOptions"]);
        client.policy.push_back(Perm::Select("allow_always"));
        call(client, "session/prompt", say(&id, "start a job")).await;
        let jobs = call(client, "_saya/jobs/list", json!({"sessionId": id})).await;
        let grants = call(client, "_saya/grants/list", json!({"sessionId": id})).await;
        assert_eq!(
            jobs["result"]["jobs"].as_array().unwrap().len(),
            1,
            "{jobs}"
        );

        let flag = if op == Op::Save {
            &holds.save
        } else {
            &holds.line
        };
        flag.store(true, Ordering::Release);
        let held = match op {
            Op::Compact => client.begin("session/prompt", say(&id, "/compact")).await,
            Op::Clear => client.begin("session/prompt", say(&id, "/clear")).await,
            Op::ModelSwitch => {
                let params = json!({"sessionId": id, "configId": "model", "value": model});
                client.begin("session/set_config_option", params).await
            }
            Op::Boundary | Op::Save => client.begin("session/prompt", say(&id, "again")).await,
        };
        tokio::time::timeout(Duration::from_secs(20), async {
            while holds.reached.load(Ordering::Acquire) == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the operation reached its hold");

        for (method, params, expect) in requests(&rig, &id, &model, op) {
            let answer = call(client, method, params).await;
            assert_eq!(
                answer["error"]["code"].as_i64(),
                expect,
                "{method}: {answer}"
            );
            if method == "_saya/jobs/list" {
                assert_eq!(answer["result"], jobs["result"], "the job stays listed");
            }
            if method == "_saya/grants/list" {
                assert_eq!(answer["result"], grants["result"], "the grant stays listed");
            }
        }
        flag.store(false, Ordering::Release);
        let done = client.finish(held).await;
        assert!(done.get("error").is_none(), "{done}");
    })
    .await;
}

/// A model the session offers that is not the one it is on.
fn other_model(options: &Value) -> String {
    let model = options
        .as_array()
        .unwrap()
        .iter()
        .find(|option| option["id"] == "model")
        .expect("a model option");
    model["options"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| row["value"].as_str())
        .find(|value| *value != model["currentValue"])
        .expect("a second model")
        .to_owned()
}

#[tokio::test]
async fn every_request_is_answered_during_a_compaction() {
    while_held("held-compact", Op::Compact).await;
}

#[tokio::test]
async fn every_request_is_answered_during_a_clear() {
    while_held("held-clear", Op::Clear).await;
}

#[tokio::test]
async fn every_request_is_answered_during_a_model_switch() {
    while_held("held-model", Op::ModelSwitch).await;
}

#[tokio::test]
async fn every_request_is_answered_at_a_turns_boundary() {
    while_held("held-boundary", Op::Boundary).await;
}

#[tokio::test]
async fn every_request_is_answered_while_the_record_is_written() {
    while_held("held-save", Op::Save).await;
}
