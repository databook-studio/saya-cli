//! The surface's end of the registry: the rows the front reads off the run's
//! work and hands the loop, only when they changed, and the `x` that stops a
//! helper through the same operation `/stop` runs.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc;

use super::jobs::JobReport;
use super::msg::Msg;
use super::run_front::Forward;
use super::view::jobs::{Kind, State};
use crate::chat::{ChatFront, Work};
use crate::commands::coding::{HelperRow, HelperState};
use crate::slash::StopTarget;

/// A run's work a test states: its rows, and what it was asked to stop.
#[derive(Default)]
struct FakeWork {
    rows: Mutex<Vec<HelperRow>>,
    stopped: Mutex<Vec<StopTarget>>,
    refuse_stop: bool,
    started: Mutex<Vec<String>>,
    background: Vec<String>,
    waiting: Mutex<Vec<(String, bool)>>,
    start_answer: Mutex<Option<Result<String, String>>>,
}

#[async_trait]
impl Work for FakeWork {
    fn rows(&self) -> Vec<HelperRow> {
        self.rows.lock().unwrap().clone()
    }
    async fn listing(&self) -> String {
        "Running work:\n  helper-2 \u{b7} explore".to_owned()
    }
    async fn start(&self, task: &str) -> Result<String, String> {
        self.started.lock().unwrap().push(task.to_owned());
        self.start_answer
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| Err(String::new()))
    }
    fn is_background(&self, id: &str) -> bool {
        self.background.iter().any(|known| known == id)
    }
    fn note_waiting(&self, id: &str, waiting: bool) {
        self.waiting.lock().unwrap().push((id.to_owned(), waiting));
    }
    fn stop(&self, target: &StopTarget) -> Result<String, String> {
        self.stopped.lock().unwrap().push(target.clone());
        if self.refuse_stop {
            Err("no such helper".to_owned())
        } else {
            Ok("stopping".to_owned())
        }
    }
}

fn row(id: &str, state: HelperState, secs: u64) -> HelperRow {
    HelperRow {
        id: id.to_owned(),
        kind: "explore".to_owned(),
        description: "map the auth module".to_owned(),
        state,
        elapsed: Duration::from_secs(secs),
        summary: Some("it is in src/auth".to_owned()),
    }
}

fn front() -> (Forward, mpsc::UnboundedReceiver<Msg>) {
    let (msgs, queue) = mpsc::unbounded_channel();
    (Forward::new(msgs), queue)
}

/// The helper rows a look handed the loop, if it handed any.
fn listed(queue: &mut mpsc::UnboundedReceiver<Msg>) -> Option<Vec<super::view::jobs::Job>> {
    match queue.try_recv() {
        Ok(Msg::Worker(worker)) => match worker.job {
            Some(JobReport::Helpers(rows)) => Some(rows),
            other => panic!("a look said something else: {other:?}"),
        },
        Ok(_) => panic!("a look sent something that is not a worker's word"),
        Err(_) => None,
    }
}

#[test]
fn a_front_with_no_work_says_nothing_about_helpers() {
    let (front, mut queue) = front();
    assert!(front.pump());
    assert!(listed(&mut queue).is_none());
}

#[test]
fn the_first_look_hands_the_rows_and_a_look_that_finds_no_change_hands_nothing() {
    let (front, mut queue) = front();
    let work = Arc::new(FakeWork::default());
    *work.rows.lock().unwrap() = vec![row("helper-2", HelperState::Running, 72)];
    front.attach_work(work.clone());
    front.pump();
    let rows = listed(&mut queue).expect("the first look hands the list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "helper-2");
    assert_eq!(rows[0].kind, Kind::Helper);
    assert_eq!(rows[0].state, State::Running);
    assert_eq!(
        rows[0].summary,
        "explore \u{b7} running 1m12s \u{b7} \"map the auth module\""
    );
    front.pump();
    assert!(listed(&mut queue).is_none(), "nothing changed");
    *work.rows.lock().unwrap() = vec![row("helper-2", HelperState::Running, 73)];
    front.pump();
    assert!(listed(&mut queue).is_some(), "the age moved on");
}

#[test]
fn every_helper_state_maps_to_the_drawers_own() {
    let (front, mut queue) = front();
    let work = Arc::new(FakeWork::default());
    *work.rows.lock().unwrap() = vec![
        row("helper-1", HelperState::Running, 1),
        row("helper-2", HelperState::Waiting, 1),
        row("helper-3", HelperState::Done { queued: true }, 1),
        row("helper-4", HelperState::Stopped, 1),
        row("helper-5", HelperState::Failed { class: None }, 1),
    ];
    front.attach_work(work);
    front.pump();
    let states: Vec<State> = listed(&mut queue)
        .unwrap()
        .iter()
        .map(|row| row.state)
        .collect();
    assert_eq!(
        states,
        vec![
            State::Running,
            State::Paused,
            State::Finished,
            State::Stopped,
            State::Failed
        ]
    );
}

#[test]
fn a_finished_helpers_summary_is_what_enter_reads() {
    let (front, mut queue) = front();
    let work = Arc::new(FakeWork::default());
    *work.rows.lock().unwrap() = vec![row("helper-3", HelperState::Done { queued: false }, 5)];
    front.attach_work(work);
    front.pump();
    let rows = listed(&mut queue).unwrap();
    assert_eq!(rows[0].result.as_deref(), Some("it is in src/auth"));
}

#[test]
fn a_new_run_replaces_the_old_ones_rows_even_with_none_of_its_own() {
    let (front, mut queue) = front();
    let old = Arc::new(FakeWork::default());
    *old.rows.lock().unwrap() = vec![row("helper-1", HelperState::Running, 1)];
    front.attach_work(old);
    front.pump();
    listed(&mut queue).unwrap();
    front.attach_work(Arc::new(FakeWork::default()));
    front.pump();
    assert_eq!(
        listed(&mut queue).expect("the drawer is cleared"),
        Vec::new()
    );
}

#[test]
fn x_on_a_helper_stops_it_through_the_one_stop_operation() {
    let (front, mut queue) = front();
    let work = Arc::new(FakeWork::default());
    front.attach_work(work.clone());
    front.cancel_job("helper-2");
    assert_eq!(
        work.stopped.lock().unwrap().as_slice(),
        [StopTarget::Helper("helper-2".to_owned())]
    );
    assert!(
        queue.try_recv().is_err(),
        "a stop that worked says nothing here"
    );
}

#[test]
fn x_on_something_that_is_not_a_helper_goes_on_to_the_jobs_panel() {
    let (front, mut queue) = front();
    let work = Arc::new(FakeWork {
        refuse_stop: true,
        ..FakeWork::default()
    });
    front.attach_work(work);
    front.cancel_job("fix-flaky");
    // No job panel is attached, so the panel's own refusal is what is said.
    let Ok(Msg::Worker(worker)) = queue.try_recv() else {
        panic!("the refusal is said");
    };
    assert_eq!(worker.message, super::jobs_desk::NO_SUCH_JOB);
}

/// What the loop was told in words, and whether it was a refusal.
fn said(queue: &mut mpsc::UnboundedReceiver<Msg>) -> (bool, String) {
    use super::direct::DirectOutcome;
    let Ok(Msg::Worker(worker)) = queue.try_recv() else {
        panic!("nothing was said");
    };
    match worker.direct {
        Some(DirectOutcome::Notice(words)) => (false, words),
        Some(DirectOutcome::Error(words)) => (true, words),
        other => panic!("said something else: {other:?}"),
    }
}

/// Lets the task a command spawned say its words.
async fn settle() {
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn bg_hands_the_task_to_the_one_start_operation_and_says_the_answer() {
    let (front, mut queue) = front();
    let front = Arc::new(front);
    let work = Arc::new(FakeWork::default());
    *work.start_answer.lock().unwrap() = Some(Ok("started helper-3 (explore)".to_owned()));
    front.attach_work(work.clone());
    front.start_helper("map the auth module".to_owned());
    settle().await;
    assert_eq!(
        work.started.lock().unwrap().as_slice(),
        ["map the auth module"]
    );
    assert_eq!(
        said(&mut queue),
        (false, "started helper-3 (explore)".to_owned())
    );
}

#[tokio::test]
async fn a_refused_bg_says_why_as_the_refusal_it_is() {
    let (front, mut queue) = front();
    let front = Arc::new(front);
    let work = Arc::new(FakeWork::default());
    *work.start_answer.lock().unwrap() = Some(Err("1 background helper is already running".into()));
    front.attach_work(work);
    front.start_helper("one more".to_owned());
    settle().await;
    assert_eq!(
        said(&mut queue),
        (true, "1 background helper is already running".to_owned())
    );
}

#[tokio::test]
async fn bg_before_the_run_is_open_says_so() {
    let (front, mut queue) = front();
    let front = Arc::new(front);
    front.start_helper("anything".to_owned());
    let (refused, words) = said(&mut queue);
    assert!(refused, "{words}");
    assert_eq!(words, super::jobs_helpers::NO_RUN_YET);
}

#[test]
fn stop_says_what_it_stopped_or_why_it_could_not() {
    let (front, mut queue) = front();
    let work = Arc::new(FakeWork::default());
    front.attach_work(work);
    front.stop_helpers(&StopTarget::All);
    assert_eq!(said(&mut queue), (false, "stopping".to_owned()));
    let work = Arc::new(FakeWork {
        refuse_stop: true,
        ..FakeWork::default()
    });
    front.attach_work(work);
    front.stop_helpers(&StopTarget::Helper("helper-9".into()));
    assert_eq!(said(&mut queue), (true, "no such helper".to_owned()));
}

#[tokio::test]
async fn work_as_a_line_prints_the_one_listing() {
    let (front, mut queue) = front();
    let front = Arc::new(front);
    front.attach_work(Arc::new(FakeWork::default()));
    front.list_work();
    settle().await;
    assert_eq!(
        said(&mut queue),
        (false, "Running work:\n  helper-2 \u{b7} explore".to_owned())
    );
}

/// The question one helper asks, in the words the operator gives the caller.
fn helper_question(id: u64) -> crate::chat::Question {
    crate::chat::Question {
        id,
        caller: "Helper helper-2 wants to run a shell command for job j-1".to_owned(),
        facts: "$ ls".to_owned(),
        ..Default::default()
    }
}

/// The question the loop was handed.
fn asked_of(queue: &mut mpsc::UnboundedReceiver<Msg>) -> crate::chat::Question {
    match queue.try_recv() {
        Ok(Msg::Chat(crate::chat::ChatEvent::Question(question))) => question,
        other => panic!("expected a question, got {other:?}"),
    }
}

#[tokio::test]
async fn a_background_helpers_ask_is_tagged_renamed_and_marks_its_row_waiting() {
    let (front, mut queue) = front();
    let front = Arc::new(front);
    let work = Arc::new(FakeWork {
        background: vec!["helper-2".to_owned()],
        ..FakeWork::default()
    });
    front.attach_work(work.clone());
    let asker = Arc::clone(&front);
    let pending = tokio::spawn(async move { asker.ask(&helper_question(7)).await });
    settle().await;
    let question = asked_of(&mut queue);
    assert_eq!(question.background.as_deref(), Some("helper-2"));
    assert_eq!(question.caller, "helper-2: run a shell command");
    assert_eq!(
        work.waiting.lock().unwrap().as_slice(),
        [("helper-2".to_owned(), true)]
    );
    front.answer(7, crate::agent::tools::consent::Answer::Once);
    assert_eq!(
        pending.await.unwrap(),
        crate::agent::tools::consent::Answer::Once
    );
    assert_eq!(
        work.waiting.lock().unwrap().as_slice(),
        [
            ("helper-2".to_owned(), true),
            ("helper-2".to_owned(), false)
        ]
    );
}

#[tokio::test]
async fn a_foreground_helpers_ask_is_exactly_what_it_was() {
    let (front, mut queue) = front();
    let front = Arc::new(front);
    let work = Arc::new(FakeWork::default());
    front.attach_work(work.clone());
    let asker = Arc::clone(&front);
    let pending = tokio::spawn(async move { asker.ask(&helper_question(8)).await });
    settle().await;
    let question = asked_of(&mut queue);
    assert_eq!(question.background, None);
    assert_eq!(question.caller, helper_question(8).caller);
    assert!(work.waiting.lock().unwrap().is_empty());
    front.answer(8, crate::agent::tools::consent::Answer::Deny);
    pending.await.unwrap();
}
