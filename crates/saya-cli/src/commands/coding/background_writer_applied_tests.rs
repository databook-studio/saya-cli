//! The session-end list of a writing helper's changes says whether they were
//! applied: applied ones are marked, the rest say they wait in the checkout and
//! how to bring them in.
#![cfg(unix)]

use super::background_writer_fixture::{Written, call, job, until};
use super::parent_turn_provider::{Reply, Scripted};
use crate::cli::CodingCommand;
use std::time::Duration;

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
async fn unapplied_changes_are_listed_as_waiting_in_the_checkout_with_how_to_apply() {
    let provider = script();
    let f = job("writer-waiting", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let done = Written::of(&f);
    tokio::time::timeout(Duration::from_secs(60), f.job.stop_background())
        .await
        .unwrap();
    let notes = f.notes();
    let line = notes
        .iter()
        .find(|line| line.contains("helper-1's changes"))
        .unwrap_or_else(|| panic!("{notes:?}"));
    assert!(line.contains("waiting to be applied"), "{line}");
    assert!(line.contains(done.checkout.to_str().unwrap()), "{line}");
    assert!(line.contains("/job apply"), "{line}");
    assert!(!line.contains("were applied"), "{line}");
}

#[tokio::test]
async fn applied_changes_are_listed_as_applied() {
    let provider = script();
    let f = job("writer-applied", &provider, "").await;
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
            candidate: "applied-candidate".into(),
            approve: true,
        })
        .await
        .unwrap();
    let digest = reviewed["source_sha256"].as_str().unwrap().to_owned();
    done.run(&application, |id| CodingCommand::Apply {
        id,
        candidate: "applied-candidate".into(),
        source_sha256: digest.clone(),
        approve: true,
    })
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(60), f.job.stop_background())
        .await
        .unwrap();
    let notes = f.notes();
    let line = notes
        .iter()
        .find(|line| line.contains("helper-1's changes"))
        .unwrap_or_else(|| panic!("{notes:?}"));
    assert!(line.contains("were applied"), "{line}");
    assert!(!line.contains("waiting to be applied"), "{line}");
    assert!(!line.contains("/job apply"), "{line}");
}
