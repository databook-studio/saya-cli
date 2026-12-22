//! Round 7b over the protocol: the fallback chain, escalation (asked through
//! `session/request_permission`), and the review role. Each endpoint is a
//! scripted provider on loopback that can answer 429/401/503 on demand, so a
//! test sees which one a request reached and no real network is touched.

use serde_json::{Value, json};

use super::phase_models_tests::{Fleet, fleet_with, keys, models_of, open, say};
use super::setup_tests::real;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

pub(super) fn routes(notes: &[Value]) -> Vec<Value> {
    notes
        .iter()
        .map(|note| note["params"]["update"].clone())
        .filter(|update| update["sessionUpdate"] == "session_info_update")
        .filter_map(|update| update["_meta"]["saya"].get("phaseModel").cloned())
        .collect()
}

pub(super) fn reasons(notes: &[Value]) -> Vec<String> {
    routes(notes)
        .iter()
        .filter_map(|model| model["reason"].as_str().map(str::to_owned))
        .collect()
}

pub(super) fn failing_reads(count: usize) -> Vec<Reply> {
    (0..count)
        .map(|_| Reply::Call {
            name: "read",
            arguments: json!({"path": "missing.txt"}),
        })
        .collect()
}

pub(super) async fn run_in(fleet: &Fleet, script: impl AsyncFnOnce(&mut Client, String)) {
    let _ = run(real(&fleet.main, &[], &keys()), async |client| {
        let id = open(client, &fleet.main).await;
        script(client, id).await;
    })
    .await;
}

#[tokio::test]
async fn a_rate_limited_build_endpoint_falls_back_and_the_next_prompt_is_home_again() {
    let fleet = fleet_with(
        "r7b-fallback",
        "[ai.roles]\nbuild = \"builder\"\nfallback = [\"sider\"]\n",
        [vec![], vec![Reply::Status(429); 60], vec![]],
    );
    let mut seen = Vec::new();
    run_in(&fleet, async |client, id| {
        let first = client.call("session/prompt", say(&id, "one")).await;
        assert!(first.get("error").is_none(), "{first}");
        client.call("session/prompt", say(&id, "two")).await;
        seen = client.notes.clone();
    })
    .await;
    assert_eq!(
        models_of(&fleet.side),
        ["side-model"; 2],
        "the fallback answered each prompt"
    );
    assert!(
        models_of(&fleet.build).len() > 16,
        "the second prompt tried the phase model first, not the fallback"
    );
    let said = routes(&seen);
    let fallback = said.iter().find(|model| model["reason"] == "fallback");
    let fallback = fallback.unwrap_or_else(|| panic!("no fallback said: {said:?}"));
    assert_eq!(fallback["profile"], "sider");
    assert_eq!(fallback["model"], "side-model");
    assert_eq!(fallback["phase"], "build");
}

#[tokio::test]
async fn an_auth_failure_is_not_a_fallback() {
    let fleet = fleet_with(
        "r7b-auth",
        "[ai.roles]\nbuild = \"builder\"\nfallback = [\"sider\"]\n",
        [vec![], vec![Reply::Status(401); 4], vec![]],
    );
    let mut seen = Vec::new();
    run_in(&fleet, async |client, id| {
        client.call("session/prompt", say(&id, "one")).await;
        seen = client.notes.clone();
    })
    .await;
    assert!(models_of(&fleet.side).is_empty(), "no fallback on a 401");
    assert!(!reasons(&seen).contains(&"fallback".to_owned()));
}

#[tokio::test]
async fn an_exhausted_chain_ends_in_the_error() {
    let fleet = fleet_with(
        "r7b-exhausted",
        "[ai.roles]\nbuild = \"builder\"\nfallback = [\"sider\"]\n",
        [
            vec![],
            vec![Reply::Status(503); 60],
            vec![Reply::Status(503); 60],
        ],
    );
    let mut answer = Value::Null;
    run_in(&fleet, async |client, id| {
        answer = client.call("session/prompt", say(&id, "one")).await;
    })
    .await;
    assert!(!models_of(&fleet.side).is_empty(), "the chain was walked");
    let text = answer.to_string();
    assert!(
        answer.get("error").is_some() || text.contains("refusal") || text.contains("error"),
        "{answer}"
    );
}
