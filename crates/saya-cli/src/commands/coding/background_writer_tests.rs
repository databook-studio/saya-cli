//! A writing background helper: admitted in a Git folder, composed in a
//! managed checkout of its own, and reviewed and applied with the operations a
//! job uses. The folder itself is never touched until the user applies.
#![cfg(unix)]

use super::CodingError;
use super::background_writer_fixture::{Held, Written, call, git_status, job, until};
use super::parent_turn_provider::{Reply, Scripted};
use crate::commands::coding::HelperState;
use serde_json::json;
use std::{fs, time::Duration};

const RUN: Duration = Duration::from_secs(60);

fn script() -> Scripted {
    Scripted::start_with_script(vec![
        Reply::Write {
            path: "made.txt",
            content: "from the helper\n",
        },
        Reply::Text("wrote made.txt"),
    ])
}

#[tokio::test]
async fn a_writer_is_admitted_in_a_git_folder_and_the_folder_stays_byte_identical() {
    let provider = script();
    let f = job("writer-admit", &provider, "").await;
    let before = git_status(&f.repository());
    let started = f
        .job
        .task_run(call("general", "helper-1", true))
        .await
        .expect("a Git folder admits a writer");
    assert_eq!(
        started,
        json!({"agent": "helper-1", "status": "started", "background": true})
    );
    until("the writer to end", || f.job.background_running() == 0).await;
    assert!(
        !f.repository().join("made.txt").exists(),
        "the helper wrote its own checkout, never the folder"
    );
    assert_eq!(git_status(&f.repository()), before);
    assert_eq!(
        fs::read_to_string(f.repository().join("tracked.txt")).unwrap(),
        "original\n"
    );
    let done = Written::of(&f);
    assert_eq!(done.files, 1);
    assert_eq!(done.paths, ["made.txt"]);
    assert!(
        done.checkout.join("made.txt").is_file(),
        "the edit is in the helper's checkout"
    );
}

#[tokio::test]
async fn a_non_git_folder_refuses_a_writer_in_the_new_words_and_stages_nothing() {
    let provider = script();
    let f = job("writer-no-git", &provider, "").await;
    fs::remove_dir_all(f.repository().join(".git")).unwrap();
    let refused = f
        .job
        .task_run(call("general", "helper-1", true))
        .await
        .expect_err("no Git folder, no writer");
    assert!(
        matches!(refused, CodingError::BackgroundWriter),
        "{refused:?}"
    );
    assert_eq!(
        refused.to_string(),
        "a writing background worker needs a Git folder; run it in the foreground or use explore"
    );
    assert_eq!(f.job.background_running(), 0);
    assert!(f.job.background_rows().is_empty());
    assert_eq!(provider.arrived(), 0, "no helper ever ran");
}

#[tokio::test]
async fn the_delivered_result_names_what_changed_and_how_to_bring_it_in() {
    let provider = script();
    let f = job("writer-result", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the result", || !f.job.background_results().is_empty()).await;
    let text = Written::of(&f).message;
    assert!(text.contains("wrote made.txt"), "{text}");
    assert!(text.contains("1 file changed"), "{text}");
    assert!(text.contains("made.txt"), "{text}");
    assert!(text.contains("/job review"), "{text}");
    assert!(text.contains("/job apply"), "{text}");
    assert!(text.contains("\"authority\":\"none\""), "{text}");
}

#[tokio::test]
async fn the_next_helper_does_not_reuse_a_writers_id() {
    let provider = script();
    let f = job("writer-ids", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let mut next = call("explore", "helper-1", true);
    next.as_object_mut().unwrap().remove("agent_id");
    let started = f.job.task_run(next).await.unwrap();
    assert_eq!(started["agent"], "helper-2");
    let mut same = call("general", "helper-1", true);
    same["agent_id"] = json!("helper-1");
    let refused = f.job.task_run(same).await.expect_err("the id is taken");
    assert!(
        matches!(refused, CodingError::InvalidRequest),
        "{refused:?}"
    );
}

#[tokio::test]
async fn the_panel_row_says_the_changes_are_ready() {
    let provider = script();
    let f = job("writer-row", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let row = f.job.background_rows().remove(0);
    assert_eq!(row.state, HelperState::Written { files: 1 });
    assert_eq!(
        row.facts(),
        "general \u{b7} done \u{b7} changes ready (1 file) \u{b7} \"write helper-1\""
    );
}

#[tokio::test]
async fn ending_the_session_keeps_the_checkout_and_lists_it_once() {
    let provider = script();
    let f = job("writer-keep", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let done = Written::of(&f);
    tokio::time::timeout(RUN, f.job.stop_background())
        .await
        .unwrap();
    assert!(
        done.checkout.join("made.txt").is_file(),
        "nothing is deleted"
    );
    let notes = f.notes();
    let kept: Vec<_> = notes
        .iter()
        .filter(|line| line.contains("helper-1's changes are kept at"))
        .collect();
    assert_eq!(kept.len(), 1, "{notes:?}");
    assert!(
        kept[0].contains(done.checkout.to_str().unwrap()),
        "{kept:?}"
    );
    assert!(kept[0].contains("/job apply"), "{kept:?}");
    f.job.stop_background().await;
    let again = f
        .notes()
        .iter()
        .filter(|line| line.contains("are kept at"))
        .count();
    assert_eq!(again, 1, "listed once");
}

#[tokio::test]
async fn stopping_a_running_writer_keeps_its_checkout_and_queues_no_result() {
    let provider = script();
    provider.hold_request(1);
    let f = job("writer-stop", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the helper's edit", || provider.arrived() >= 2).await;
    let held = Held::of(&f);
    assert!(
        f.job
            .stop_background_helper(&saya_types::AgentId::parse("helper-1").unwrap())
    );
    provider.release();
    until("the writer to end", || f.job.background_running() == 0).await;
    assert!(f.job.background_results().is_empty());
    assert_eq!(f.job.background_rows()[0].state, HelperState::Stopped);
    assert!(held.checkout.join("made.txt").is_file(), "the edit stays");
}

#[tokio::test]
async fn the_notice_says_the_changes_are_ready() {
    let provider = script();
    let f = job("writer-notice", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("its notice", || !f.notes().is_empty()).await;
    let notes = f.notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("helper-1 finished (general, ")
            && notes[0].contains(" \u{b7} changes ready (1 file) \u{2014} "),
        "{}",
        notes[0]
    );
}

#[tokio::test]
async fn a_rewind_of_the_folder_does_not_mark_a_writers_result() {
    let provider = script();
    provider.hold_request(1);
    let f = job("writer-rewind", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the helper's edit", || provider.arrived() >= 2).await;
    f.job.background.note_rewind();
    provider.release();
    until("the result", || !f.job.background_results().is_empty()).await;
    let text = Written::of(&f).message;
    assert!(
        !text.contains("rewound"),
        "the writer never saw the folder: {text}"
    );
}

/// A mode that writes nothing launches no writing worker: no checkout is made
/// in the user's repository and no model is called.
#[tokio::test]
async fn read_only_launches_no_writer_and_adds_no_checkout() {
    let provider = script();
    let f = job("writer-read-only", &provider, "").await;
    let checkouts = || {
        let listed = std::process::Command::new("git")
            .arg("-C")
            .arg(f.repository())
            .args(["worktree", "list", "--porcelain"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&listed.stdout).into_owned()
    };
    let before = checkouts();
    f.job
        .approval_mode()
        .set(saya_agent::ApprovalPolicy::ReadOnly)
        .unwrap();
    let refused = f
        .job
        .task_run(call("general", "helper-1", true))
        .await
        .expect_err("read-only starts no writer");
    assert!(refused.to_string().contains("read-only"), "{refused}");
    assert_eq!(checkouts(), before, "no checkout was added");
    assert_eq!(f.job.background_running(), 0);
    assert_eq!(provider.arrived(), 0, "no helper ever ran");
}
