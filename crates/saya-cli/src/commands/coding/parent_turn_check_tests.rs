//! The configured `[job.check]` through a real root turn: an edit is followed
//! by the user's command, its failure is in the next request, and nothing is
//! added when it is absent, passing, or not admitted by the shell's policy.

#![cfg(unix)]

use super::TurnInputs;
use super::parent_turn_fixture::{in_place_checked, in_place_writing};
use super::parent_turn_provider::{Reply, Scripted};
use saya_agent::{ApprovalPolicy, NoopEventSink};
use std::time::Duration;

/// Load ceiling, not a product bound.
const RUN: Duration = Duration::from_secs(120);
const FAILING: &str = r#""sh", "-c", "echo check-says-broken; touch ran-check; exit 1""#;
const PASSING: &str = r#""sh", "-c", "touch ran-check; exit 0""#;

fn edit_then_answer() -> Vec<Reply> {
    vec![
        Reply::Write {
            path: "new.txt",
            content: "x\n",
        },
        Reply::Text("done"),
    ]
}

async fn run(fixture: &super::parent_turn_fixture::Fixture) {
    let turn = tokio::time::timeout(
        RUN,
        fixture.job.run_open(&NoopEventSink, TurnInputs::default()),
    )
    .await
    .expect("the turn settles");
    assert!(turn.is_ok(), "{:?}", turn.err());
}

fn marker(fixture: &super::parent_turn_fixture::Fixture) -> bool {
    fixture.root.join("repo").join("ran-check").exists()
}

fn carrying(bodies: &[String], needle: &str) -> Vec<usize> {
    bodies.iter().map(|b| b.matches(needle).count()).collect()
}

#[tokio::test]
async fn an_edit_runs_the_check_and_its_failure_is_in_the_next_request() {
    let provider = Scripted::start_with_script(edit_then_answer());
    let fixture = in_place_checked(
        "check-fails",
        &provider.endpoint,
        FAILING,
        ApprovalPolicy::Bypass,
    )
    .await;
    run(&fixture).await;
    let bodies = provider.bodies();
    assert_eq!(bodies.len(), 2, "the edit and the answer after it");
    assert_eq!(carrying(&bodies, "check-says-broken"), vec![0, 1]);
    assert!(
        bodies[1].contains("[check \u{b7} untrusted tool output] sh exit=1"),
        "{}",
        &bodies[1]
    );
    assert!(marker(&fixture), "the check ran in the folder");
}

#[tokio::test]
async fn a_passing_check_adds_nothing_to_the_conversation() {
    let provider = Scripted::start_with_script(edit_then_answer());
    let fixture = in_place_checked(
        "check-passes",
        &provider.endpoint,
        PASSING,
        ApprovalPolicy::Bypass,
    )
    .await;
    run(&fixture).await;
    let bodies = provider.bodies();
    assert_eq!(carrying(&bodies, "[check"), vec![0, 0]);
    assert!(marker(&fixture), "it still ran");
}

#[tokio::test]
async fn a_policy_that_refuses_the_command_refuses_the_check() {
    // `ask` with no operator attached: the same refusal the shell gives.
    let provider = Scripted::start_with_script(edit_then_answer());
    let fixture = in_place_checked(
        "check-refused",
        &provider.endpoint,
        FAILING,
        ApprovalPolicy::Ask,
    )
    .await;
    run(&fixture).await;
    assert_eq!(
        carrying(&provider.bodies(), "check-says-broken"),
        vec![0, 0]
    );
    assert!(!marker(&fixture), "a refused check never spawns");
}

#[tokio::test]
async fn without_the_setting_requests_carry_nothing_of_the_check() {
    let configured = Scripted::start_with_script(edit_then_answer());
    let with = in_place_checked(
        "check-parity-a",
        &configured.endpoint,
        PASSING,
        ApprovalPolicy::Bypass,
    )
    .await;
    run(&with).await;
    let plain = Scripted::start_with_script(edit_then_answer());
    let without = in_place_writing("check-parity-b", &plain.endpoint).await;
    run(&without).await;
    assert!(without.job.check_results().is_none());
    assert!(!marker(&without));
    let tools = |body: &str| {
        let value: serde_json::Value = serde_json::from_str(body).unwrap();
        value["tools"].clone()
    };
    let (a, b) = (configured.bodies(), plain.bodies());
    assert_eq!(a.len(), b.len(), "the same requests");
    assert!(!b.iter().any(|body| body.contains("[check")));
    assert_eq!(tools(&a[0]), tools(&b[0]), "no tool is added or reworded");
}
