//! A turn's route: the endpoint a provider chain moves to when the serving one
//! stays unavailable (fallback).

mod route_support;

use route_support::{Recording, Step, member, route_changes, run};
use saya_agent::{
    AgentError, AgentEvent, ProviderError, RouteReason, SpendingStop, SwitchingProvider,
};

fn rate_limited() -> Step {
    Step::Fail(ProviderError::Unavailable("provider returned 429".into()))
}

#[tokio::test]
async fn a_rate_limited_primary_falls_back_to_the_next_after_its_retries() {
    let (primary, primary_seen) = member("main", "primary-model", vec![rate_limited()]);
    let (backup, backup_seen) = member("backup", "backup-model", vec![Step::Answer("from backup")]);
    let chain = SwitchingProvider::new(primary, vec![backup]);
    let sink = Recording::default();
    let output = run(&chain, &sink).await.expect("the backup answers");
    assert_eq!(output.answer, "from backup");
    // The first attempt plus two retries, then the next endpoint, on its own model.
    assert_eq!(primary_seen.lock().unwrap().len(), 3);
    assert_eq!(*backup_seen.lock().unwrap(), ["backup-model"]);
    assert_eq!(
        route_changes(&sink),
        [(
            RouteReason::Fallback,
            Some("backup".into()),
            "backup-model".into()
        )]
    );
}

#[tokio::test]
async fn an_auth_failure_never_falls_back_and_the_error_shows() {
    let unauthorized = Step::Fail(ProviderError::Request("provider returned 401".into()));
    let (primary, _) = member("main", "primary-model", vec![unauthorized]);
    let (backup, backup_seen) = member("backup", "backup-model", vec![Step::Answer("nope")]);
    let chain = SwitchingProvider::new(primary, vec![backup]);
    let sink = Recording::default();
    let error = run(&chain, &sink).await.expect_err("a config error shows");
    assert!(
        matches!(&error, AgentError::Provider(ProviderError::Request(text)) if text.contains("401")),
        "{error:?}"
    );
    assert!(backup_seen.lock().unwrap().is_empty());
    assert!(route_changes(&sink).is_empty());
}

/// Every endpoint counts into the same limit, so there is nowhere to go.
#[tokio::test]
async fn a_spending_limit_is_asked_once_and_moves_to_no_other_endpoint() {
    let stop = SpendingStop {
        limit: "limits.day_cost_usd".into(),
        limit_micros: 5_000_000,
        spent_micros: 5_100_000,
        message: "the day's limit is reached".into(),
    };
    let limit = Step::Fail(ProviderError::SpendingLimit(Box::new(stop.clone())));
    let (primary, seen) = member("main", "primary-model", vec![limit]);
    let (backup, backup_seen) = member("backup", "backup-model", vec![Step::Answer("nope")]);
    let chain = SwitchingProvider::new(primary, vec![backup]);
    let sink = Recording::default();
    let error = run(&chain, &sink).await.expect_err("nothing is sent");
    assert!(
        matches!(&error, AgentError::Provider(ProviderError::SpendingLimit(held)) if **held == stop),
        "{error:?}"
    );
    let recovery = |event: &AgentEvent| matches!(event, AgentEvent::ProviderRecovery { .. });
    assert!(!sink.0.lock().unwrap().iter().any(recovery));
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert!(backup_seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_exhausted_chain_ends_in_the_error() {
    let (primary, _) = member("main", "primary-model", vec![rate_limited()]);
    let (one, one_seen) = member("one", "one-model", vec![rate_limited()]);
    let (two, two_seen) = member("two", "two-model", vec![rate_limited()]);
    let chain = SwitchingProvider::new(primary, vec![one, two]);
    let sink = Recording::default();
    let error = run(&chain, &sink).await.expect_err("nothing answers");
    assert!(
        matches!(error, AgentError::Provider(ProviderError::Unavailable(_))),
        "{error:?}"
    );
    assert!(!one_seen.lock().unwrap().is_empty() && !two_seen.lock().unwrap().is_empty());
    let changes = route_changes(&sink);
    assert_eq!(changes.len(), 2, "{changes:?}");
}

#[tokio::test]
async fn the_next_turn_starts_on_the_phase_model_again() {
    let (primary, primary_seen) = member(
        "main",
        "primary-model",
        vec![
            rate_limited(),
            rate_limited(),
            rate_limited(),
            Step::Answer("home again"),
        ],
    );
    let (backup, backup_seen) = member("backup", "backup-model", vec![Step::Answer("from backup")]);
    let chain = SwitchingProvider::new(primary, vec![backup]);
    let first = Recording::default();
    assert_eq!(run(&chain, &first).await.unwrap().answer, "from backup");
    let second = Recording::default();
    assert_eq!(run(&chain, &second).await.unwrap().answer, "home again");
    assert_eq!(primary_seen.lock().unwrap().len(), 4);
    assert_eq!(backup_seen.lock().unwrap().len(), 1);
    assert!(route_changes(&second).is_empty());
}

#[tokio::test]
async fn a_chain_with_no_fallback_is_the_plain_provider() {
    let (primary, _) = member("main", "primary-model", vec![Step::Answer("plain")]);
    let chain = SwitchingProvider::new(primary, Vec::new());
    assert_eq!(
        run(&chain, &Recording::default()).await.unwrap().answer,
        "plain"
    );
}
