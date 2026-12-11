//! `[job.check]` after a shell call or a helper changed files: owed when the
//! working tree moved, not when it did not, and never in a mode that cannot
//! write. Over a Git working tree, which is what the change is read from.

#![cfg(unix)]

use super::TurnInputs;
use super::parent_turn_fixture::{Fixture, in_place_checked};
use super::parent_turn_provider::{Reply, Scripted};
use crate::agent::tools::coding::root_change;
use saya_agent::{ApprovalPolicy, CancellationToken, NoopEventSink};
use serde_json::json;
use std::time::Duration;

/// Load ceiling, not a product bound.
const RUN: Duration = Duration::from_secs(120);
const FAILING: &str = r#""sh", "-c", "echo check-says-broken; touch ran-check; exit 1""#;

fn git_init(fixture: &Fixture) {
    let status = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(fixture.root.join("repo"))
        .status()
        .expect("git runs");
    assert!(status.success());
}

fn marker(fixture: &Fixture) -> bool {
    fixture.root.join("repo").join("ran-check").exists()
}

async fn run(fixture: &Fixture) {
    let turn = tokio::time::timeout(
        RUN,
        fixture.job.run_open(&NoopEventSink, TurnInputs::default()),
    )
    .await
    .expect("the turn settles");
    assert!(turn.is_ok(), "{:?}", turn.err());
}

fn shell(command: &'static str) -> Vec<Reply> {
    vec![
        Reply::Call {
            name: "shell",
            arguments: json!({ "command": command }),
        },
        Reply::Text("done"),
    ]
}

#[tokio::test]
async fn a_shell_call_that_changed_files_runs_the_check() {
    let provider = Scripted::start_with_script(shell("echo made > from-shell.txt"));
    let fixture = in_place_checked(
        "shell-changes",
        &provider.endpoint,
        FAILING,
        ApprovalPolicy::Bypass,
    )
    .await;
    git_init(&fixture);
    run(&fixture).await;
    assert!(marker(&fixture), "the check ran after the shell call");
    let bodies = provider.bodies();
    assert!(
        bodies
            .last()
            .is_some_and(|b| b.contains("[check \u{b7} untrusted tool output] sh exit=1")),
        "{bodies:?}"
    );
}

#[tokio::test]
async fn a_shell_call_that_changed_nothing_does_not() {
    let provider = Scripted::start_with_script(shell("echo only-reading"));
    let fixture = in_place_checked(
        "shell-reads",
        &provider.endpoint,
        FAILING,
        ApprovalPolicy::Bypass,
    )
    .await;
    git_init(&fixture);
    run(&fixture).await;
    assert!(!marker(&fixture), "nothing changed, so no check");
}

#[tokio::test]
async fn a_helper_that_wrote_a_file_runs_the_check() {
    let provider = Scripted::start_with_script(vec![
        Reply::Text("the root composes its tools, and with them the check"),
        Reply::Write {
            path: "helper.txt",
            content: "from the helper\n",
        },
        Reply::Text("helper done"),
    ]);
    let fixture = in_place_checked(
        "helper-writes",
        &provider.endpoint,
        FAILING,
        ApprovalPolicy::Bypass,
    )
    .await;
    git_init(&fixture);
    run(&fixture).await;
    assert!(!marker(&fixture), "nothing was changed yet");
    let job = &fixture.job;
    let seen = root_change::before(job, "helpers").await;
    assert!(seen.is_some(), "a stamp was read before the helper");
    let args = json!({
        "description": "write one file",
        "prompt": "write helper.txt",
        "subagent_type": "general",
        "agent_id": "helper-1",
    });
    job.task_run(args).await.unwrap();
    root_change::after(job, seen).await;
    let check = job.check_results().expect("a check is configured");
    check.poll(&CancellationToken::new()).await;
    assert!(marker(&fixture), "the check ran after the helper wrote");
}

#[tokio::test]
async fn read_only_mode_reads_no_stamp_and_owes_no_check() {
    let provider = Scripted::start_with_script(Vec::new());
    let fixture = in_place_checked(
        "shell-read-only",
        &provider.endpoint,
        FAILING,
        ApprovalPolicy::ReadOnly,
    )
    .await;
    git_init(&fixture);
    assert!(root_change::before(&fixture.job, "shell").await.is_none());
    assert!(root_change::before(&fixture.job, "helpers").await.is_none());
    assert!(!marker(&fixture));
}
