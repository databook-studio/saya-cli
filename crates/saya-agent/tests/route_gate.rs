//! A gated endpoint is used only while its gate is open, and is otherwise as if
//! it were not configured.

mod route_support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use route_support::{Step, member};
use saya_agent::{
    ChatProvider, ChatRequest, EscalationMode, EscalationTrigger, ProviderError, RouteGate,
    SwitchingProvider,
};

#[derive(Default)]
struct Gate {
    closed: AtomicBool,
    refused: AtomicUsize,
}

impl RouteGate for Gate {
    fn open(&self) -> bool {
        !self.closed.load(Ordering::SeqCst)
    }

    fn refused(&self) {
        self.refused.fetch_add(1, Ordering::SeqCst);
    }
}

fn closed() -> Arc<Gate> {
    let gate = Arc::new(Gate::default());
    gate.closed.store(true, Ordering::SeqCst);
    gate
}

fn asked() -> ChatRequest {
    ChatRequest::new("main-model", Vec::new())
}

fn outage() -> ProviderError {
    ProviderError::Unavailable("down".into())
}

#[tokio::test]
async fn a_closed_escalation_or_review_endpoint_is_not_used() {
    let gate = closed();
    let (primary, home) = member("main", "main-model", vec![Step::Answer("x")]);
    let (strong, _) = member("strong", "strong-model", vec![]);
    let (checker, _) = member("checker", "checker-model", vec![]);
    let reviewing = Arc::new(AtomicBool::new(true));
    let chain = SwitchingProvider::new(primary, Vec::new())
        .with_escalation(strong.gated(Arc::clone(&gate) as _), EscalationMode::Auto)
        .with_review(checker.gated(Arc::clone(&gate) as _), reviewing);
    assert_eq!(chain.begin_run(), None);
    let moved = chain.escalate(EscalationTrigger::NoProgress).await;
    assert_eq!(moved, None);
    assert!(chain.complete(asked()).await.is_ok());
    assert_eq!(*home.lock().unwrap(), ["main-model"]);
    assert_eq!(gate.refused.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_fallback_is_skipped_or_left_when_its_gate_closes() {
    let gate = Arc::new(Gate::default());
    let (primary, home) = member("main", "main-model", vec![Step::Answer("x")]);
    let (far, away) = member("far", "far-model", vec![Step::Answer("y")]);
    let chain = SwitchingProvider::new(primary, vec![far.gated(Arc::clone(&gate) as _)]);
    assert!(chain.has_route_left());
    assert!(chain.advance_route(&outage()).is_some());
    assert!(chain.complete(asked()).await.is_ok());
    assert_eq!(*away.lock().unwrap(), ["far-model"]);
    // Data arrives while the run is on it: the next request goes home.
    gate.closed.store(true, Ordering::SeqCst);
    assert!(chain.complete(asked()).await.is_ok());
    assert_eq!(*home.lock().unwrap(), ["main-model"]);
    assert_eq!(away.lock().unwrap().len(), 1);
    assert!(!chain.has_route_left());
    assert_eq!(chain.advance_route(&outage()), None);
}
