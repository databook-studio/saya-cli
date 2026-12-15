//! The team over real background helpers: a reader in the session and a writer
//! in a checkout of its own, scripted providers on loopback.

use super::{Action, ControlError, Status};
use crate::commands::coding::background_writer_fixture::{Written, call, job, until};
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};

fn reader() -> Scripted {
    Scripted::start_with_script(vec![Reply::FruitlessGrep, Reply::Text("looked everywhere")])
}

fn writer() -> Scripted {
    Scripted::start_with_script(vec![
        Reply::Write {
            path: "made.txt",
            content: "from the worker\n",
        },
        Reply::Text("wrote made.txt"),
    ])
}

#[tokio::test]
async fn a_background_reader_joins_the_team_and_leaves_a_tail() {
    let provider = reader();
    provider.hold_request(0);
    let f = job("team-reader", &provider, "").await;
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    let team = f.job.handles().team();
    let worker = team
        .worker("helper-1")
        .expect("a background helper is a worker");
    assert_eq!(worker.status, Status::Running);
    assert_eq!(worker.label, "write helper-1");
    assert_eq!(worker.facts.agent_type, "explore");
    assert!(worker.facts.background && !worker.facts.allow_write);
    provider.release();
    until("the reader to end", || f.job.background_running() == 0).await;
    let done = team.worker("helper-1").unwrap();
    assert_eq!(done.status, Status::Done);
    assert!(done.tail.is_some(), "a finished worker carries its tail");
    assert!(!done.has_changes, "a reader changes nothing");
    let mut delivered = Vec::new();
    f.job.background_results().deliver(&mut delivered);
    assert!(
        delivered[0]
            .content
            .contains(r#""tail":{"files":[],"open":[],"tests":[]}"#),
        "the delivered result carries the tail: {}",
        delivered[0].content
    );
}

#[tokio::test]
async fn a_foreground_helper_is_not_a_worker() {
    let provider = reader();
    let f = job("team-foreground", &provider, "").await;
    f.job
        .task_run(call("explore", "helper-1", false))
        .await
        .unwrap();
    assert!(f.job.handles().team().workers().is_empty());
}

#[tokio::test]
async fn a_worker_reads_the_message_at_its_next_step_and_shows_its_step() {
    let provider = reader();
    provider.hold_request(1);
    let f = job("team-message", &provider, "").await;
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    let team = f.job.handles().team();
    until("the worker's first call to run", || provider.arrived() == 2).await;
    let step = team
        .worker("helper-1")
        .unwrap()
        .step
        .expect("a step is shown");
    assert!(step.starts_with("grep nothing-matches"), "{step}");
    team.send("lead", "helper-1", "also check the docs")
        .unwrap();
    provider.release();
    until("the reader to end", || f.job.background_running() == 0).await;
    let bodies = provider.bodies();
    assert!(
        bodies
            .last()
            .unwrap()
            .contains("From lead: also check the docs"),
        "the worker's next request carries the message"
    );
}

#[tokio::test]
async fn cancelling_a_worker_ends_it_without_a_result_for_the_lead() {
    let provider = reader();
    provider.hold_request(0);
    let f = job("team-cancel", &provider, "").await;
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    assert_eq!(
        f.job.team_control("helper-1", Action::Cancel),
        Ok(Status::Cancelled)
    );
    provider.release();
    until("the worker to end", || f.job.background_running() == 0).await;
    let team = f.job.handles().team();
    assert_eq!(team.worker("helper-1").unwrap().status, Status::Cancelled);
    assert_eq!(team.live(), 0);
    assert!(f.job.background_results().is_empty(), "no result is queued");
    assert_eq!(
        f.job.team_control("helper-1", Action::Cancel),
        Err(ControlError::Finished("helper-1".into()))
    );
}

#[tokio::test]
async fn pausing_and_resuming_move_the_status_and_resume_needs_a_pause() {
    let provider = reader();
    provider.hold_request(0);
    let f = job("team-pause", &provider, "").await;
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    assert_eq!(
        f.job.team_control("helper-1", Action::Resume),
        Err(ControlError::NotPaused("helper-1".into()))
    );
    assert_eq!(
        f.job.team_control("helper-1", Action::Pause),
        Ok(Status::Paused)
    );
    let team = f.job.handles().team();
    assert_eq!(team.worker("helper-1").unwrap().status, Status::Paused);
    assert_eq!(
        f.job.team_control("helper-1", Action::Resume),
        Ok(Status::Running)
    );
    assert!(matches!(
        f.job.team_control("helper-9", Action::Pause),
        Err(ControlError::Unknown(name, known)) if name == "helper-9" && known == ["helper-1"]
    ));
    provider.release();
    until("the worker to end", || f.job.background_running() == 0).await;
}

#[tokio::test]
async fn a_writer_is_a_worker_whose_tail_names_what_it_changed() {
    let provider = writer();
    let f = job("team-writer", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let done = Written::of(&f);
    let worker = f.job.handles().team().worker("helper-1").unwrap();
    assert_eq!(worker.status, Status::Done);
    assert!(worker.facts.allow_write && worker.has_changes);
    assert_eq!(worker.files, ["made.txt"]);
    assert_eq!(worker.tail.unwrap().files, done.paths);
    assert!(
        done.message.contains("\"tail\""),
        "the delivered result carries the tail"
    );
}

#[tokio::test]
async fn a_writer_reads_a_message_at_its_next_step() {
    let provider = writer();
    provider.hold_request(0);
    let f = job("team-writer-mail", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer's first request", || provider.arrived() == 1).await;
    f.job
        .handles()
        .team()
        .send("user", "helper-1", "name the file made.txt")
        .unwrap();
    provider.release();
    until("the writer to end", || f.job.background_running() == 0).await;
    assert!(
        provider
            .bodies()
            .last()
            .unwrap()
            .contains("From the user: name the file made.txt")
    );
}

#[tokio::test]
async fn a_worker_waiting_for_the_operator_says_so() {
    let provider = reader();
    provider.hold_request(0);
    let f = job("team-waiting", &provider, "").await;
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    f.job.note_background_waiting("helper-1", true);
    let team = f.job.handles().team();
    assert_eq!(
        team.worker("helper-1").unwrap().status,
        Status::WaitingApproval
    );
    f.job.note_background_waiting("helper-1", false);
    assert_eq!(team.worker("helper-1").unwrap().status, Status::Running);
    provider.release();
    until("the worker to end", || f.job.background_running() == 0).await;
}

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
        Status::Paused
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
        Status::Paused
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
}
