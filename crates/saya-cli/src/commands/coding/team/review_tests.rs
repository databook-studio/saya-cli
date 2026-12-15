//! A writer's changes reviewed and applied through the team's operations.

use super::review::{FileChange, ReviewError};
use crate::commands::coding::background_writer_fixture::{call, job, until};
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};
use std::fs;

fn writer() -> Scripted {
    Scripted::start_with_script(vec![
        Reply::Write {
            path: "made.txt",
            content: "from the worker\nsecond line\n",
        },
        Reply::Text("wrote made.txt"),
    ])
}

#[tokio::test]
async fn a_finished_writers_files_are_counted_and_its_diff_is_stated() {
    let provider = writer();
    let f = job("team-review", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let review = f
        .job
        .team_review("helper-1")
        .await
        .expect("a writer with changes");
    assert_eq!(
        review.files,
        [FileChange {
            path: "made.txt".into(),
            added: 2,
            removed: 0
        }]
    );
    assert!(
        review.diff.contains("made.txt") && review.diff.contains("+from the worker"),
        "{}",
        review.diff
    );
    assert!(!review.truncated);
    assert!(
        !f.repository().join("made.txt").exists(),
        "a review changes no file"
    );
    let again = f
        .job
        .team_review("helper-1")
        .await
        .expect("a second review of the same checkout");
    assert_eq!(again.files, review.files);
}

#[tokio::test]
async fn applying_a_review_lands_the_files_and_a_moved_folder_is_never_overwritten() {
    let provider = writer();
    let f = job("team-apply", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let review = f.job.team_review("helper-1").await.unwrap();
    fs::write(
        f.repository().join("made.txt"),
        "the user got there first\n",
    )
    .unwrap();
    let refused = f.job.team_apply("helper-1", &review).await;
    assert!(
        refused.is_err(),
        "a moved folder is never overwritten: {refused:?}"
    );
    assert_eq!(
        fs::read_to_string(f.repository().join("made.txt")).unwrap(),
        "the user got there first\n"
    );
    fs::remove_file(f.repository().join("made.txt")).unwrap();
    let review = f.job.team_review("helper-1").await.unwrap();
    let applied = f.job.team_apply("helper-1", &review).await.unwrap();
    assert_eq!(applied, ["made.txt"]);
    assert_eq!(
        fs::read_to_string(f.repository().join("made.txt")).unwrap(),
        "from the worker\nsecond line\n"
    );
}

#[tokio::test]
async fn a_worker_that_is_running_unknown_or_read_only_has_nothing_to_review() {
    let provider = Scripted::start_with_script(vec![Reply::Text("nothing to change")]);
    provider.hold_request(0);
    let f = job("team-review-none", &provider, "").await;
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    assert_eq!(
        f.job.team_review("helper-1").await.unwrap_err(),
        ReviewError::Running("helper-1".into())
    );
    assert_eq!(
        f.job.team_review("helper-9").await.unwrap_err(),
        ReviewError::Unknown("helper-9".into())
    );
    provider.release();
    until("the reader to end", || f.job.background_running() == 0).await;
    assert_eq!(
        f.job.team_review("helper-1").await.unwrap_err(),
        ReviewError::NothingToReview("helper-1".into())
    );
}
