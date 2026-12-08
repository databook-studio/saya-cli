//! Bringing a writing helper's changes in: review shows the diff, apply needs
//! fresh approval and lands in the folder, and a folder that changed under the
//! helper is never overwritten. The operations are the ones a job uses.
#![cfg(unix)]

use super::CodingError;
use super::background_writer_fixture::{Written, call, job, until};
use super::parent_turn_provider::{Reply, Scripted};
use crate::cli::CodingCommand;
use std::fs;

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
async fn review_shows_the_diff_and_apply_needs_approval_then_lands_in_the_folder() {
    let provider = script();
    let f = job("writer-apply", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let done = Written::of(&f);
    let application = f.job.application();
    let reviewed = done
        .run(&application, |id| CodingCommand::Review {
            id,
            candidate: "writer-candidate".into(),
            approve: true,
        })
        .await
        .unwrap();
    let diff = reviewed["diff"].to_string();
    assert!(diff.contains("from the helper"), "{diff}");
    assert_eq!(reviewed["apply_requires_fresh_approval"], true);
    let digest = reviewed["source_sha256"].as_str().unwrap().to_owned();
    let apply = |approve| {
        let digest = digest.clone();
        move |id| CodingCommand::Apply {
            id,
            candidate: "writer-candidate".into(),
            source_sha256: digest.clone(),
            approve,
        }
    };
    let refused = done.run(&application, apply(false)).await.unwrap_err();
    assert!(
        matches!(refused, CodingError::ApprovalRequired),
        "{refused:?}"
    );
    assert!(!f.repository().join("made.txt").exists());
    done.run(&application, apply(true)).await.unwrap();
    assert_eq!(
        fs::read_to_string(f.repository().join("made.txt")).unwrap(),
        "from the helper\n"
    );
}

#[tokio::test]
async fn apply_is_refused_when_the_folder_changed_under_the_helper() {
    let provider = Scripted::start_with_script(vec![
        Reply::Write {
            path: "tracked.txt",
            content: "helper version\n",
        },
        Reply::Text("edited tracked.txt"),
    ]);
    let f = job("writer-conflict", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    fs::write(f.repository().join("tracked.txt"), b"user version\n").unwrap();
    let done = Written::of(&f);
    let application = f.job.application();
    let outcome = done
        .run(&application, |id| CodingCommand::Review {
            id,
            candidate: "conflict-candidate".into(),
            approve: true,
        })
        .await;
    let applied = match outcome {
        Err(error) => Err(error),
        Ok(review) => {
            let digest = review["source_sha256"].as_str().unwrap().to_owned();
            done.run(&application, |id| CodingCommand::Apply {
                id,
                candidate: "conflict-candidate".into(),
                source_sha256: digest.clone(),
                approve: true,
            })
            .await
        }
    };
    assert!(applied.is_err(), "a changed folder is never overwritten");
    assert_eq!(
        fs::read_to_string(f.repository().join("tracked.txt")).unwrap(),
        "user version\n"
    );
}
