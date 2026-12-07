//! A message steered into a running turn reaches the model before its next
//! request, on the run's first turn and on every later one, and a message sent
//! when no turn runs is refused so its sender keeps it.

#![cfg(unix)]

use super::TurnInputs;
use super::parent_turn_fixture::in_place;
use super::parent_turn_provider::{Reply, Scripted};
use saya_agent::{AgentEvent, AgentEventSink, NoopEventSink, SteeringError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Load ceiling, not a product bound.
const RUN: Duration = Duration::from_secs(120);
const WORDS: &str = "prefer the orders table";

#[derive(Default)]
struct Recording(Arc<Mutex<Vec<AgentEvent>>>);

#[async_trait::async_trait]
impl AgentEventSink for Recording {
    async fn emit(&self, event: AgentEvent) {
        self.0.lock().unwrap().push(event);
    }
}

impl Recording {
    fn steered(&self) -> Vec<u32> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|event| match event {
                AgentEvent::Steered { count } => Some(*count),
                _ => None,
            })
            .collect()
    }
}

/// Waits until `requests` have reached the provider, then steers and releases.
async fn steer_once(
    provider: &Scripted,
    job: &super::NativeCodingJob,
    requests: usize,
) -> Result<(), SteeringError> {
    while provider.arrived() < requests {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let sent = job.steer_turn(WORDS);
    provider.release();
    sent
}

fn carrying(bodies: &[String]) -> Vec<usize> {
    bodies
        .iter()
        .map(|body| body.matches(WORDS).count())
        .collect()
}

#[tokio::test]
async fn a_steer_during_the_first_turn_is_in_the_next_request_once() {
    let provider =
        Scripted::start_with_script(vec![Reply::FruitlessGrep, Reply::Text("steered answer")]);
    provider.hold_first();
    let fixture = in_place("steer-first", &provider.endpoint).await;
    let sink = Recording::default();
    let (turn, sent) = tokio::join!(
        tokio::time::timeout(RUN, fixture.job.run_open(&sink, TurnInputs::default())),
        steer_once(&provider, &fixture.job, 1),
    );
    assert!(turn.expect("the turn settles").is_ok());
    assert_eq!(sent, Ok(()));
    assert_eq!(carrying(&provider.bodies()), vec![0, 1]);
    assert_eq!(sink.steered(), vec![1]);
}

#[tokio::test]
async fn a_steer_during_a_later_turn_is_in_the_next_request_once() {
    let provider = Scripted::start_with_script(vec![
        Reply::Text("first"),
        Reply::FruitlessGrep,
        Reply::Text("second"),
    ]);
    provider.hold_request(1);
    let fixture = in_place("steer-later", &provider.endpoint).await;
    let first = fixture.job.run_open(&NoopEventSink, TurnInputs::default());
    assert!(tokio::time::timeout(RUN, first).await.unwrap().is_ok());
    let sink = Recording::default();
    let (turn, sent) = tokio::join!(
        tokio::time::timeout(RUN, fixture.job.run_next_turn(&sink, "second message")),
        steer_once(&provider, &fixture.job, 2),
    );
    assert!(turn.expect("the turn settles").is_ok());
    assert_eq!(sent, Ok(()));
    assert_eq!(carrying(&provider.bodies()), vec![0, 0, 1]);
    assert_eq!(sink.steered(), vec![1]);
}

#[tokio::test]
async fn a_steer_with_no_turn_running_is_refused() {
    let provider = Scripted::start_with_script(vec![Reply::Text("done")]);
    let fixture = in_place("steer-idle", &provider.endpoint).await;
    assert_eq!(fixture.job.steer_turn(WORDS), Err(SteeringError::Closed));
    let turn = fixture.job.run_open(&NoopEventSink, TurnInputs::default());
    assert!(tokio::time::timeout(RUN, turn).await.unwrap().is_ok());
    assert_eq!(fixture.job.steer_turn(WORDS), Err(SteeringError::Closed));
}
