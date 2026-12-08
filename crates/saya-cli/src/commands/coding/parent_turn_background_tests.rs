//! A background helper that ends while a turn runs has its result in the very
//! next request, once; Esc ends the turn and never the helper; a result that
//! arrives with no turn running starts nothing and rides the next message.

#![cfg(unix)]

use super::TurnInputs;
use super::parent_turn_fixture::in_place_writing as in_place;
use super::parent_turn_provider::{Reply, Scripted};
use saya_agent::{AgentEvent, AgentEventSink, NoopEventSink};
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Load ceiling, not a product bound.
const RUN: Duration = Duration::from_secs(120);
const TAG: &str = "[background helper helper-1";

#[derive(Default)]
struct Recording(Arc<Mutex<Vec<u32>>>);

#[async_trait::async_trait]
impl AgentEventSink for Recording {
    async fn emit(&self, event: AgentEvent) {
        if let AgentEvent::BackgroundDelivered { count } = event {
            self.0.lock().unwrap().push(count);
        }
    }
}

fn launch() -> serde_json::Value {
    json!({
        "description": "scan the notes",
        "prompt": "scan the notes",
        "subagent_type": "explore",
        "agent_id": "helper-1",
        "background": true,
    })
}

fn carrying(bodies: &[String]) -> Vec<usize> {
    bodies
        .iter()
        .map(|body| body.matches(TAG).count())
        .collect()
}

async fn until(what: &str, mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(RUN, async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

/// The helper ends before the turn's first request is built: the result is in
/// that request, once, and the loop reports it only after the request was
/// accepted. (A helper that ends while a turn runs joins at the same boundary;
/// the loop-level test in `saya-agent` drives that ordering.)
#[tokio::test]
async fn a_queued_result_is_in_the_turns_request_once() {
    let provider = Scripted::start_with_script(vec![
        Reply::Text("the helper's findings"),
        Reply::Text("root done"),
    ]);
    let fixture = in_place("background-queued", &provider.endpoint).await;
    fixture.job.deliver_background_through(Arc::new(|_| {}));
    fixture.job.task_run(launch()).await.unwrap();
    until("the result to queue", || {
        !fixture.job.background_results().is_empty()
    })
    .await;
    let sink = Recording::default();
    let turn = tokio::time::timeout(RUN, fixture.job.run_open(&sink, TurnInputs::default()))
        .await
        .expect("the turn settles");
    assert!(turn.is_ok(), "{:?}", turn.err());
    assert_eq!(
        carrying(&provider.bodies()),
        vec![0, 1],
        "only the turn's request"
    );
    assert!(provider.bodies()[1].contains("the helper's findings"));
    assert_eq!(
        *sink.0.lock().unwrap(),
        vec![1],
        "reported once, after acceptance"
    );
    assert!(fixture.job.background_results().is_empty());
    let next = fixture.job.run_next_turn(&NoopEventSink, "and now?");
    assert!(tokio::time::timeout(RUN, next).await.unwrap().is_ok());
    assert_eq!(
        *carrying(&provider.bodies()).last().unwrap(),
        0,
        "not delivered twice"
    );
}

/// Esc ends the turn; the helper, held at the provider, keeps running, and its
/// result - which arrives with no turn running - starts no request.
#[tokio::test]
async fn esc_keeps_the_helper_and_an_idle_result_wakes_nothing() {
    let provider = Scripted::start_with_script(vec![
        Reply::Text("the helper's findings"),
        Reply::Text("never asked"),
        Reply::Text("next answer"),
    ]);
    provider.hold_request(0);
    let fixture = in_place("background-esc", &provider.endpoint).await;
    fixture.job.deliver_background_through(Arc::new(|_| {}));
    fixture.job.task_run(launch()).await.unwrap();
    until("the helper's request", || provider.arrived() >= 1).await;
    let drive = async {
        until("a turn to run", || {
            fixture.job.turn_cancellation().is_some()
        })
        .await;
        fixture
            .job
            .turn_cancellation()
            .expect("a turn runs")
            .cancel();
    };
    let (turn, ()) = tokio::join!(
        tokio::time::timeout(
            RUN,
            fixture.job.run_open(&NoopEventSink, TurnInputs::default())
        ),
        drive,
    );
    let _ = turn.expect("the cancelled turn settles");
    assert_eq!(
        fixture.job.background.running(),
        1,
        "Esc did not stop the helper"
    );
    provider.release();
    until("the result to queue", || {
        !fixture.job.background_results().is_empty()
    })
    .await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    let arrived = provider.arrived();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(
        provider.arrived(),
        arrived,
        "an idle parent sends no request"
    );
    let sink = Recording::default();
    let next = fixture.job.run_next_turn(&sink, "what did it find?");
    assert!(tokio::time::timeout(RUN, next).await.unwrap().is_ok());
    assert_eq!(
        *carrying(&provider.bodies()).last().unwrap(),
        1,
        "the next message carries it"
    );
    assert_eq!(*sink.0.lock().unwrap(), vec![1]);
}

fn notes_of(fixture: &super::parent_turn_fixture::Fixture) -> Arc<Mutex<Vec<String>>> {
    let notes = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&notes);
    fixture
        .job
        .deliver_background_through(Arc::new(move |line| sink.lock().unwrap().push(line)));
    notes
}

/// The run's end (`/clear`, `/resume`, quit all end it) stops the helper that is
/// still working and says so once.
#[tokio::test]
async fn ending_the_run_stops_a_working_helper_and_says_so() {
    let provider = Scripted::start_with_script(vec![
        Reply::Text("first answer"),
        Reply::Text("the helper's findings"),
    ]);
    provider.hold_request(1);
    let fixture = in_place("background-end-running", &provider.endpoint).await;
    let notes = notes_of(&fixture);
    let first = fixture.job.run_open(&NoopEventSink, TurnInputs::default());
    assert!(tokio::time::timeout(RUN, first).await.unwrap().is_ok());
    fixture.job.task_run(launch()).await.unwrap();
    until("the helper's request", || provider.arrived() >= 2).await;
    let ended = tokio::time::timeout(RUN, fixture.job.run_finish(None)).await;
    provider.release();
    assert!(ended.expect("the end must not wait for the helper").is_ok());
    assert_eq!(fixture.job.background.running(), 0);
    assert!(fixture.job.background_results().is_empty());
    assert_eq!(
        *notes.lock().unwrap(),
        vec!["stopped 1 background helper".to_owned()]
    );
}

/// A finished helper's result nobody read is dropped at the run's end, with the
/// same single note.
#[tokio::test]
async fn ending_the_run_drops_an_undelivered_result_and_says_so() {
    let provider = Scripted::start_with_script(vec![
        Reply::Text("first answer"),
        Reply::Text("the helper's findings"),
    ]);
    let fixture = in_place("background-end-queued", &provider.endpoint).await;
    let notes = notes_of(&fixture);
    let first = fixture.job.run_open(&NoopEventSink, TurnInputs::default());
    assert!(tokio::time::timeout(RUN, first).await.unwrap().is_ok());
    fixture.job.task_run(launch()).await.unwrap();
    until("the result to queue", || {
        !fixture.job.background_results().is_empty()
    })
    .await;
    assert!(
        tokio::time::timeout(RUN, fixture.job.run_finish(None))
            .await
            .unwrap()
            .is_ok()
    );
    assert!(fixture.job.background_results().is_empty());
    let notes = notes.lock().unwrap();
    assert_eq!(
        notes.last().unwrap(),
        "dropped 1 undelivered result",
        "{notes:?}"
    );
}

/// Where background helpers can exist the session no longer follows the turn,
/// so the turn's own stop must still end a helper that turn launched in the
/// foreground: the call returns well inside the provider's own request timeout.
#[tokio::test]
async fn esc_still_ends_the_foreground_helper_a_turn_launched() {
    let provider = Scripted::start_with_script(vec![
        Reply::Text("root"),
        Reply::Text("the helper's findings"),
    ]);
    provider.hold_first();
    let fixture = in_place("background-esc-foreground", &provider.endpoint).await;
    fixture.job.deliver_background_through(Arc::new(|_| {}));
    let foreground = json!({
        "description": "scan the notes",
        "prompt": "scan the notes",
        "subagent_type": "explore",
        "agent_id": "helper-1",
    });
    let drive = async {
        until("the root's request", || provider.arrived() >= 1).await;
        let call = fixture.job.task_run(foreground);
        let stop = async {
            // The helper is admitted and then given a moment to be working on
            // its request: a stop that lands while a helper is still being
            // composed waits for it to reach a point that observes it.
            until("the helper to be live", || {
                futures_util::FutureExt::now_or_never(fixture.job.active_helpers()) == Some(1)
            })
            .await;
            tokio::time::sleep(Duration::from_millis(1000)).await;
            fixture
                .job
                .turn_cancellation()
                .expect("a turn runs")
                .cancel();
            std::time::Instant::now()
        };
        let (result, stopped_at) = tokio::join!(call, stop);
        (result.is_ok(), stopped_at.elapsed())
    };
    let (turn, (ended, after)) = tokio::join!(
        tokio::time::timeout(
            RUN,
            fixture.job.run_open(&NoopEventSink, TurnInputs::default())
        ),
        drive,
    );
    provider.release();
    let _ = turn;
    assert!(ended, "the helper's call returns its own summary");
    assert!(
        after < Duration::from_secs(3),
        "the turn's stop reached the helper: it took {after:?}"
    );
    assert_eq!(
        fixture.job.background.running(),
        0,
        "it was never a background helper"
    );
}
