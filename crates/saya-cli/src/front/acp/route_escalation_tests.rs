//! Round 7b over the protocol, part two: escalation (asked through
//! `session/request_permission`), the review role and the escalate command.

use serde_json::{Value, json};

use super::phase_models_tests::{fleet_with, models_of, say};
use super::route_wire_tests::{failing_reads, reasons, routes, run_in};
use super::test_client::{Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

const ESCALATION: &str = "[ai.roles]\nbuild = \"builder\"\nescalate = \"planner\"\n";

#[tokio::test]
async fn a_stuck_run_asks_to_escalate_and_a_yes_moves_the_rest_of_the_turn_and_the_phase() {
    let fleet = fleet_with(
        "r7b-escalate",
        ESCALATION,
        [vec![], failing_reads(9), vec![]],
    );
    let (mut asked, mut seen, mut view) = (Vec::new(), Vec::new(), Value::Null);
    run_in(&fleet, async |client, id| {
        client.policy.push_back(Perm::Select("allow_once"));
        let done = client.call("session/prompt", say(&id, "fix it")).await;
        assert!(done.get("error").is_none(), "{done}");
        asked = client.asked.clone();
        seen = client.notes.clone();
        view = client
            .call("_saya/session/phaseModels", json!({"sessionId": id}))
            .await;
    })
    .await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    let ask = &asked[0]["params"];
    assert_eq!(ask["_meta"]["saya"]["escalation"]["profile"], "planner");
    assert_eq!(ask["_meta"]["saya"]["escalation"]["model"], "plan-model");
    assert!(ask["_meta"]["saya"]["escalation"]["reason"].is_string());
    assert!(
        ask["toolCall"]["title"]
            .as_str()
            .unwrap()
            .contains("Switch to planner")
    );
    let kinds: Vec<&str> = ask["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["allow_once", "reject_once"]);
    assert_eq!(
        models_of(&fleet.build).len(),
        3,
        "three failed reads on the build model"
    );
    assert!(
        !models_of(&fleet.plan).is_empty(),
        "the rest of the turn is on the escalate model"
    );
    assert!(reasons(&seen).contains(&"escalate".to_owned()), "{seen:?}");
    assert_eq!(view["result"]["build"]["profile"], "planner", "{view}");
    assert_eq!(view["result"]["build"]["overridden"], true);
    assert_eq!(view["result"]["escalated"]["profile"], "planner");
}

#[tokio::test]
async fn a_no_keeps_the_turn_on_the_phase_model_and_is_asked_once() {
    let mut script = failing_reads(7);
    script.push(Reply::Text("limped home"));
    let fleet = fleet_with("r7b-refuse", ESCALATION, [vec![], script, vec![]]);
    let mut asked = Vec::new();
    run_in(&fleet, async |client, id| {
        client.policy.push_back(Perm::Select("reject_once"));
        client.call("session/prompt", say(&id, "fix it")).await;
        asked = client.asked.clone();
    })
    .await;
    assert_eq!(asked.len(), 1, "once per turn");
    assert!(models_of(&fleet.plan).is_empty());
}

#[tokio::test]
async fn the_session_escalate_method_switches_now_and_refuses_without_a_role() {
    let fleet = fleet_with("r7b-now", ESCALATION, [vec![], vec![], vec![]]);
    let (mut moved, mut again) = (Value::Null, Value::Null);
    run_in(&fleet, async |client, id| {
        moved = client
            .call("_saya/session/escalate", json!({"sessionId": id}))
            .await;
        client.call("session/prompt", say(&id, "hello")).await;
        again = client
            .call("_saya/session/escalate", json!({"sessionId": "nope"}))
            .await;
    })
    .await;
    assert_eq!(moved["result"]["build"]["profile"], "planner", "{moved}");
    assert_eq!(moved["result"]["escalated"]["profile"], "planner");
    assert_eq!(
        models_of(&fleet.plan),
        ["plan-model"],
        "the next prompt runs there"
    );
    assert_eq!(again["error"]["code"], -32002, "{again}");
}

#[tokio::test]
async fn escalate_without_an_escalate_role_is_refused() {
    let fleet = fleet_with("r7b-norole", "", [vec![], vec![], vec![]]);
    let mut answer = Value::Null;
    run_in(&fleet, async |client, id| {
        answer = client
            .call("_saya/session/escalate", json!({"sessionId": id}))
            .await;
    })
    .await;
    assert_eq!(answer["error"]["code"], -32002, "{answer}");
    assert!(
        answer["error"]["message"]
            .as_str()
            .unwrap()
            .contains("escalate")
    );
}

#[tokio::test]
async fn the_review_method_runs_on_the_review_role_read_only() {
    let fleet = fleet_with(
        "r7b-review",
        "[ai.roles]\nbuild = \"builder\"\nreview = \"planner\"\n",
        [vec![], vec![], vec![]],
    );
    std::fs::create_dir(fleet.main.folder.join(".git")).unwrap();
    let (mut started, mut seen, mut view) = (Value::Null, Vec::new(), Value::Null);
    run_in(&fleet, async |client, id| {
        started = client
            .call("_saya/session/review", json!({"sessionId": id}))
            .await;
        seen = client.notes.clone();
        view = client
            .call("_saya/session/phaseModels", json!({"sessionId": id}))
            .await;
    })
    .await;
    assert!(started.get("error").is_none(), "{started}");
    assert_eq!(
        models_of(&fleet.plan),
        ["plan-model"],
        "the review ran on its endpoint"
    );
    assert!(models_of(&fleet.build).is_empty());
    let review = routes(&seen)
        .into_iter()
        .find(|model| model["reason"] == "review")
        .unwrap_or_else(|| panic!("no review said: {seen:?}"));
    assert_eq!(review["phase"], "review");
    assert_eq!(review["profile"], "planner");
    assert_eq!(view["result"]["review"]["profile"], "planner", "{view}");
}

#[tokio::test]
async fn the_review_method_refuses_a_folder_that_is_not_a_git_checkout() {
    let fleet = fleet_with("r7b-nogit", "", [vec![], vec![], vec![]]);
    let mut answer = Value::Null;
    run_in(&fleet, async |client, id| {
        answer = client
            .call("_saya/session/review", json!({"sessionId": id}))
            .await;
    })
    .await;
    assert_eq!(answer["error"]["code"], -32002, "{answer}");
    assert!(answer["error"]["message"].as_str().unwrap().contains("git"));
}

#[tokio::test]
async fn version_two_is_advertised() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"];
    assert_eq!(caps["phaseModels"], json!({"version": 2}), "{answer}");
}

#[tokio::test]
async fn the_escalate_slash_command_moves_the_phase_like_the_method() {
    let fleet = fleet_with("r7b-slash", ESCALATION, [vec![], vec![], vec![]]);
    let mut view = Value::Null;
    run_in(&fleet, async |client, id| {
        client.call("session/prompt", say(&id, "/escalate")).await;
        client.call("session/prompt", say(&id, "now work")).await;
        view = client
            .call("_saya/session/phaseModels", json!({"sessionId": id}))
            .await;
    })
    .await;
    assert_eq!(
        models_of(&fleet.plan),
        ["plan-model"],
        "the next prompt runs there"
    );
    assert_eq!(view["result"]["escalated"]["profile"], "planner", "{view}");
}

#[tokio::test]
async fn the_escalate_slash_command_without_a_role_says_the_refusal() {
    let fleet = fleet_with("r7b-slash-no", "", [vec![], vec![], vec![]]);
    let mut seen = Vec::new();
    run_in(&fleet, async |client, id| {
        client.call("session/prompt", say(&id, "/escalate")).await;
        seen = client.notes.clone();
    })
    .await;
    let text = serde_json::to_string(&seen).unwrap();
    assert!(
        text.contains(crate::interactive::session::phase::NO_ESCALATE_ROLE),
        "{text}"
    );
}
