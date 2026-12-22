//! A review turn runs on the review endpoint while the review flag is raised,
//! and the next turn is back on the phase model.

mod route_support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use route_support::{Recording, Step, member, route_changes, run};
use saya_agent::{RouteReason, SwitchingProvider};

fn rate_limited() -> Step {
    Step::Fail(saya_agent::ProviderError::Unavailable("429".into()))
}

#[tokio::test]
async fn a_raised_review_flag_starts_the_run_on_the_review_endpoint() {
    let (primary, primary_seen) = member("main", "main-model", vec![Step::Answer("built")]);
    let (review, review_seen) = member("reviewer", "review-model", vec![Step::Answer("reviewed")]);
    let flag = Arc::new(AtomicBool::new(true));
    let chain = SwitchingProvider::new(primary, Vec::new()).with_review(review, Arc::clone(&flag));
    let sink = Recording::default();
    assert_eq!(run(&chain, &sink).await.unwrap().answer, "reviewed");
    assert_eq!(*review_seen.lock().unwrap(), ["review-model"]);
    assert!(primary_seen.lock().unwrap().is_empty());
    assert_eq!(
        route_changes(&sink),
        [(
            RouteReason::Review,
            Some("reviewer".into()),
            "review-model".into()
        )]
    );
    // The flag drops with the review; the next run is on the phase model.
    flag.store(false, Ordering::SeqCst);
    let next = Recording::default();
    assert_eq!(run(&chain, &next).await.unwrap().answer, "built");
    assert!(route_changes(&next).is_empty());
}

#[tokio::test]
async fn without_the_flag_the_review_endpoint_is_never_used() {
    let (primary, _) = member("main", "main-model", vec![Step::Answer("built")]);
    let (review, review_seen) = member("reviewer", "review-model", vec![Step::Answer("reviewed")]);
    let chain = SwitchingProvider::new(primary, Vec::new())
        .with_review(review, Arc::new(AtomicBool::new(false)));
    assert_eq!(
        run(&chain, &Recording::default()).await.unwrap().answer,
        "built"
    );
    assert!(review_seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unavailable_review_endpoint_falls_back_like_any_other() {
    let (primary, _) = member("main", "main-model", vec![Step::Answer("built")]);
    let (review, _) = member("reviewer", "review-model", vec![rate_limited()]);
    let (backup, backup_seen) = member(
        "backup",
        "backup-model",
        vec![Step::Answer("backup review")],
    );
    let chain = SwitchingProvider::new(primary, vec![backup])
        .with_review(review, Arc::new(AtomicBool::new(true)));
    let sink = Recording::default();
    assert_eq!(run(&chain, &sink).await.unwrap().answer, "backup review");
    assert_eq!(*backup_seen.lock().unwrap(), ["backup-model"]);
    let reasons: Vec<_> = route_changes(&sink).into_iter().map(|c| c.0).collect();
    assert_eq!(reasons, [RouteReason::Review, RouteReason::Fallback]);
}
