//! What a pause, a resume and a cancel report, and the tokens a worker used,
//! over real background helpers on scripted providers.

use std::sync::{Arc, Mutex};

use super::{Action, Message, Status, TeamListener, WorkerView};
use crate::commands::coding::background_writer_fixture::{Case, call, job, until};
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};

fn reader() -> Scripted {
    Scripted::start_with_script(vec![Reply::FruitlessGrep, Reply::Text("looked everywhere")])
}

#[derive(Default)]
struct Heard(Mutex<Vec<(Status, u64)>>);

impl TeamListener for Heard {
    fn worker(&self, view: &WorkerView) {
        self.0.lock().unwrap().push((view.status, view.seq));
    }
    fn message(&self, _message: &Message) {}
}

fn listen(f: &Case) -> Arc<Heard> {
    let heard = Arc::new(Heard::default());
    f.job.handles().team().set_listener(heard.clone());
    heard
}

fn status(f: &Case) -> Status {
    f.job.handles().team().worker("helper-1").unwrap().status
}

#[tokio::test]
async fn a_pause_says_running_until_the_worker_reaches_its_boundary() {
    let provider = reader();
    provider.hold_request(0);
    let f = job("team-pause-boundary", &provider, "").await;
    let heard = listen(&f);
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    assert_eq!(
        f.job.team_control("helper-1", Action::Pause),
        Ok(Status::Running),
        "the pause is asked for, not yet held"
    );
    assert_eq!(status(&f), Status::Running);
    assert!(
        !heard
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|(s, _)| *s == Status::Paused),
        "nothing says paused yet"
    );
    provider.release();
    until("the worker to hold at its boundary", || {
        status(&f) == Status::Paused
    })
    .await;
    assert_eq!(
        f.job.team_control("helper-1", Action::Resume),
        Ok(Status::Running)
    );
    assert_eq!(status(&f), Status::Running);
    until("the worker to end", || f.job.background_running() == 0).await;
    assert_eq!(status(&f), Status::Done);
    let seqs: Vec<u64> = heard
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|(_, seq)| *seq)
        .collect();
    assert!(seqs.windows(2).all(|pair| pair[0] < pair[1]), "{seqs:?}");
}

#[tokio::test]
async fn a_pause_taken_back_before_the_boundary_is_never_announced() {
    let provider = reader();
    provider.hold_request(0);
    let f = job("team-pause-undone", &provider, "").await;
    let heard = listen(&f);
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    f.job.team_control("helper-1", Action::Pause).unwrap();
    assert_eq!(
        f.job.team_control("helper-1", Action::Resume),
        Ok(Status::Running),
        "a pause still on its way can be taken back"
    );
    provider.release();
    until("the worker to end", || f.job.background_running() == 0).await;
    assert_eq!(status(&f), Status::Done);
    assert!(
        !heard
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|(s, _)| *s == Status::Paused),
        "the worker never held"
    );
}

#[tokio::test]
async fn a_cancel_is_announced_once() {
    let provider = reader();
    provider.hold_request(0);
    let f = job("team-cancel-once", &provider, "").await;
    let heard = listen(&f);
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
    assert_eq!(status(&f), Status::Cancelled);
    let cancelled = heard
        .0
        .lock()
        .unwrap()
        .iter()
        .filter(|(s, _)| *s == Status::Cancelled)
        .count();
    assert_eq!(cancelled, 1, "one update says cancelled");
}

#[tokio::test]
async fn a_readers_tokens_are_what_its_provider_reported() {
    let provider = reader();
    let f = job("team-tokens-reader", &provider, "").await;
    f.job
        .task_run(call("explore", "helper-1", true))
        .await
        .unwrap();
    until("the worker to end", || f.job.background_running() == 0).await;
    let worker = f.job.handles().team().worker("helper-1").unwrap();
    assert_eq!(worker.tokens, Some((20, 10)), "two requests of 10 and 5");
}

#[tokio::test]
async fn a_writers_tokens_are_what_its_provider_reported() {
    let provider = Scripted::start_with_script(vec![
        Reply::Write {
            path: "made.txt",
            content: "from the worker\n",
        },
        Reply::Text("wrote made.txt"),
    ]);
    let f = job("team-tokens-writer", &provider, "").await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let worker = f.job.handles().team().worker("helper-1").unwrap();
    assert_eq!(worker.tokens, Some((20, 10)), "two requests of 10 and 5");
}
