//! A stuck run moves to the escalate endpoint: after the same call failed
//! three times in a row, or when the progress guards say the run stopped
//! moving. It asks first unless it is set to go on its own, and goes once.

mod route_support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use route_support::{Recording, Step, member, route_changes, run_with, tool};
use saya_agent::{
    AgentLimits, EscalationAsker, EscalationMode, EscalationTrigger, ProgressLimits, RouteChange,
    RouteReason, SwitchingProvider,
};

struct Asker {
    allow: bool,
    asked: Arc<AtomicUsize>,
    reasons: Arc<std::sync::Mutex<Vec<EscalationTrigger>>>,
}

#[async_trait]
impl EscalationAsker for Asker {
    async fn allow(&self, _: &RouteChange, trigger: EscalationTrigger) -> bool {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.reasons.lock().unwrap().push(trigger);
        self.allow
    }
}

fn asker(allow: bool) -> (EscalationMode, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let asker = Asker {
        allow,
        asked: Arc::clone(&asked),
        reasons: Arc::default(),
    };
    (EscalationMode::Ask(Arc::new(asker)), asked)
}

fn limits() -> AgentLimits {
    AgentLimits {
        progress: Some(ProgressLimits::default()),
        ..AgentLimits::default()
    }
}

/// A primary that calls the failing tool `calls` times, then answers.
fn flailing(calls: usize, then: &'static str) -> Vec<Step> {
    let mut steps = vec![Step::Call("flaky"); calls];
    steps.push(Step::Answer(then));
    steps
}

#[tokio::test]
async fn three_failures_of_one_call_move_the_run_to_the_escalate_endpoint() {
    let (primary, primary_seen) = member("main", "main-model", flailing(9, "never"));
    let (strong, strong_seen) = member("strong", "strong-model", vec![Step::Answer("fixed")]);
    let (mode, asked) = asker(true);
    let chain = SwitchingProvider::new(primary, Vec::new()).with_escalation(strong, mode);
    let sink = Recording::default();
    let output = run_with(&chain, &sink, vec![tool("flaky")], limits())
        .await
        .expect("the strong model answers");
    assert_eq!(output.answer, "fixed");
    assert_eq!(primary_seen.lock().unwrap().len(), 3);
    assert_eq!(*strong_seen.lock().unwrap(), ["strong-model"]);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    assert_eq!(
        route_changes(&sink),
        [(
            RouteReason::Escalate,
            Some("strong".into()),
            "strong-model".into()
        )]
    );
}

#[tokio::test]
async fn an_automatic_escalation_does_not_ask() {
    let (primary, _) = member("main", "main-model", flailing(9, "never"));
    let (strong, _) = member("strong", "strong-model", vec![Step::Answer("fixed")]);
    let chain =
        SwitchingProvider::new(primary, Vec::new()).with_escalation(strong, EscalationMode::Auto);
    let sink = Recording::default();
    let output = run_with(&chain, &sink, vec![tool("flaky")], limits())
        .await
        .unwrap();
    assert_eq!(output.answer, "fixed");
    assert_eq!(route_changes(&sink).len(), 1);
}

#[tokio::test]
async fn a_refused_escalation_stays_on_the_phase_model_and_is_not_asked_again() {
    let (primary, primary_seen) = member("main", "main-model", flailing(7, "limped home"));
    let (strong, strong_seen) = member("strong", "strong-model", vec![Step::Answer("unused")]);
    let (mode, asked) = asker(false);
    let chain = SwitchingProvider::new(primary, Vec::new()).with_escalation(strong, mode);
    let sink = Recording::default();
    let output = run_with(&chain, &sink, vec![tool("flaky")], limits())
        .await
        .unwrap();
    assert_eq!(output.answer, "limped home");
    assert_eq!(asked.load(Ordering::SeqCst), 1, "once per turn");
    assert!(strong_seen.lock().unwrap().is_empty());
    assert_eq!(primary_seen.lock().unwrap().len(), 8);
    assert!(route_changes(&sink).is_empty());
}

#[tokio::test]
async fn a_run_that_stopped_moving_escalates_instead_of_winding_down() {
    // The same call returning the same result again and again is the repeat
    // guard's stop; the stronger endpoint gets the run rather than the wind-down.
    let (primary, _) = member("main", "main-model", vec![Step::Call("probe")]);
    let (strong, strong_seen) = member("strong", "strong-model", vec![Step::Answer("moved on")]);
    let chain =
        SwitchingProvider::new(primary, Vec::new()).with_escalation(strong, EscalationMode::Auto);
    let sink = Recording::default();
    let output = run_with(&chain, &sink, vec![tool("probe")], limits())
        .await
        .unwrap();
    assert_eq!(output.answer, "moved on");
    assert_eq!(strong_seen.lock().unwrap().len(), 1);
    assert_eq!(route_changes(&sink).len(), 1);
}

#[tokio::test]
async fn without_an_escalate_endpoint_nothing_changes() {
    let (primary, primary_seen) = member("main", "main-model", flailing(4, "done"));
    let chain = SwitchingProvider::new(primary, Vec::new());
    let sink = Recording::default();
    let output = run_with(&chain, &sink, vec![tool("flaky")], limits())
        .await
        .unwrap();
    assert_eq!(output.answer, "done");
    assert_eq!(primary_seen.lock().unwrap().len(), 5);
    assert!(route_changes(&sink).is_empty());
}
