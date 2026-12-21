//! The job verbs as the team's operations, over real background helpers.

use super::ops_tests::{reader, writer};
use super::{Action, Status};
use crate::commands::coding::background_writer_fixture::{Held, call, job, until};

fn verb(
    f: &crate::commands::coding::background_writer_fixture::Case,
    kind: &str,
) -> crate::cli::CodingCommand {
    use crate::cli::CodingCommand;
    let id = f.job.job_id().to_string();
    let agent = "helper-1".to_owned();
    match kind {
        "message" => CodingCommand::Message {
            id,
            agent,
            text: "also check the docs".into(),
        },
        "pause" => CodingCommand::Pause { id, agent },
        "continue" => CodingCommand::Continue { id, agent },
        _ => CodingCommand::CancelChild { id, agent },
    }
}

#[tokio::test]
async fn the_job_verbs_are_the_team_operations_for_a_reader() {
    let provider = reader();
    provider.hold_request(0);
    let f = job("team-verbs", &provider, "").await;
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    f.job.control_command(verb(&f, "message")).await.unwrap();
    let logged = f.job.handles().team().messages(5);
    assert_eq!(logged.len(), 1, "the person's message is in the team's log");
    assert_eq!(
        (logged[0].from.as_str(), logged[0].to.as_str()),
        ("user", "helper-1")
    );
    f.job.control_command(verb(&f, "pause")).await.unwrap();
    assert_eq!(
        f.job.handles().team().worker("helper-1").unwrap().status,
        Status::Running,
        "a pause is held at the worker's next boundary, not at once"
    );
    f.job.control_command(verb(&f, "continue")).await.unwrap();
    assert_eq!(
        f.job.handles().team().worker("helper-1").unwrap().status,
        Status::Running
    );
    f.job.control_command(verb(&f, "cancel")).await.unwrap();
    assert_eq!(
        f.job.handles().team().worker("helper-1").unwrap().status,
        Status::Cancelled
    );
    provider.release();
    until("the worker to end", || f.job.background_running() == 0).await;
    assert!(f.job.background_results().is_empty());
}

#[tokio::test]
async fn the_job_verbs_reach_a_writer_too() {
    let provider = writer();
    provider.hold_request(0);
    let f = job("team-verbs-writer", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer's first request", || provider.arrived() == 1).await;
    f.job.control_command(verb(&f, "message")).await.unwrap();
    f.job.control_command(verb(&f, "pause")).await.unwrap();
    assert_eq!(
        f.job.handles().team().worker("helper-1").unwrap().status,
        Status::Running,
        "a pause is held at the worker's next boundary, not at once"
    );
    f.job.control_command(verb(&f, "continue")).await.unwrap();
    provider.release();
    until("the writer to end", || f.job.background_running() == 0).await;
    assert!(
        provider
            .bodies()
            .last()
            .unwrap()
            .contains("From the user: also check the docs")
    );
}

#[tokio::test]
async fn cancelling_a_writer_stops_its_job_and_ends_it_cancelled() {
    let provider = writer();
    provider.hold_request(0);
    let f = job("team-cancel-writer", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer's first request", || provider.arrived() == 1).await;
    assert_eq!(
        f.job.team_control("helper-1", Action::Cancel),
        Ok(Status::Cancelled)
    );
    provider.release();
    until("the writer to end", || f.job.background_running() == 0).await;
    let team = f.job.handles().team();
    assert_eq!(team.worker("helper-1").unwrap().status, Status::Cancelled);
    assert!(
        f.job.background_results().is_empty(),
        "no result for a cancel the lead asked for"
    );
    assert!(
        !f.repository().join("made.txt").exists(),
        "the folder is untouched"
    );
    // The writer's own job really stopped: a cancelled job acts on no reply,
    // so it makes no second request and writes nothing in its checkout.
    let held = Held::of(&f);
    let settle = std::time::Instant::now() + std::time::Duration::from_millis(1500);
    while std::time::Instant::now() < settle {
        assert_eq!(provider.arrived(), 1, "no request after the cancel");
        assert!(!held.checkout.join("made.txt").exists(), "nothing written");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}
