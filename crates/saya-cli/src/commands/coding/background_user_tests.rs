//! The user's own way into the registry: `/bg` starts a helper through the
//! model's call, `/stop` ends one, and the rows say how each stands.
#![cfg(unix)]

use super::CodingError;
use super::background::view::HelperState;
use super::direct_root_fixture::{RootFixture, fixture_with_endpoint_and_agents};
use super::task_flow_background_fixture::Gated;
use std::{
    sync::{Arc, Mutex, atomic::Ordering},
    time::Duration,
};

const RUN: Duration = Duration::from_secs(30);

async fn job(
    label: &str,
    provider: &Gated,
    agents: &str,
    deliver: bool,
) -> (RootFixture, Arc<Mutex<Vec<String>>>) {
    let f = fixture_with_endpoint_and_agents(
        label,
        vec!["tracked.txt".into()],
        &provider.endpoint,
        agents,
    )
    .await;
    let notes = Arc::new(Mutex::new(Vec::new()));
    if deliver {
        let sink = Arc::clone(&notes);
        f.job
            .deliver_background_through(Arc::new(move |line| sink.lock().unwrap().push(line)));
    }
    (f, notes)
}

async fn until(what: &str, mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(RUN, async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

#[tokio::test]
async fn bg_starts_a_read_only_explore_helper_and_lists_it() {
    let provider = Gated::start();
    let (f, _) = job("bg-start", &provider, "", true).await;
    let id = tokio::time::timeout(
        RUN,
        f.job
            .start_background_helper("look at helper-1\nthen the session store"),
    )
    .await
    .expect("starting does not wait for the helper")
    .unwrap();
    assert_eq!(id, "helper-1");
    let rows = f.job.background_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, "explore");
    assert_eq!(rows[0].description, "look at helper-1");
    assert_eq!(rows[0].state, HelperState::Running);
    assert_eq!(f.job.background_running(), 1);
    provider.open.store(true, Ordering::Release);
    until("the helper to end", || f.job.background_running() == 0).await;
    let rows = f.job.background_rows();
    assert_eq!(rows[0].state, HelperState::Done { queued: true });
    assert_eq!(
        rows[0].summary.as_deref(),
        Some("helper-1 finished its piece")
    );
}

#[tokio::test]
async fn bg_is_refused_where_no_result_can_come_back_and_leaves_nothing() {
    let provider = Gated::start();
    let (f, _) = job("bg-no-surface", &provider, "", false).await;
    let refused = f
        .job
        .start_background_helper("look around")
        .await
        .expect_err("a surface that cannot deliver refuses");
    assert!(
        matches!(refused, CodingError::InvalidRequest),
        "{refused:?}"
    );
    assert!(f.job.background_rows().is_empty());
}

#[tokio::test]
async fn bg_meets_the_same_cap_as_the_model_path() {
    let provider = Gated::start();
    let (f, _) = job("bg-cap", &provider, "[agents]\nmax_background = 1\n", true).await;
    f.job.start_background_helper("one").await.unwrap();
    let refused = f
        .job
        .start_background_helper("two")
        .await
        .expect_err("the cap is one");
    assert_eq!(
        refused.to_string(),
        "1 background helper is already running"
    );
    assert_eq!(f.job.background_rows().len(), 1);
}

#[tokio::test]
async fn stopping_one_helper_says_who_stopped_it_and_queues_no_result() {
    let provider = Gated::start();
    let (f, notes) = job("bg-stop-one", &provider, "", true).await;
    let id = f.job.start_background_helper("one").await.unwrap();
    assert!(
        f.job
            .stop_background_helper(&saya_types::AgentId::parse(&id).unwrap())
    );
    until("the helper to end", || f.job.background_running() == 0).await;
    until("its one notice", || !notes.lock().unwrap().is_empty()).await;
    assert_eq!(
        notes.lock().unwrap().as_slice(),
        ["helper-1 stopped by user"]
    );
    assert!(f.job.background_results().is_empty());
    assert_eq!(f.job.background_rows()[0].state, HelperState::Stopped);
}

#[tokio::test]
async fn stopping_all_stops_each_running_helper_and_counts_them() {
    let provider = Gated::start();
    let (f, _) = job("bg-stop-all", &provider, "", true).await;
    f.job.start_background_helper("one").await.unwrap();
    f.job.start_background_helper("two").await.unwrap();
    assert_eq!(f.job.stop_background_helpers(), 2);
    assert_eq!(f.job.stop_background_helpers(), 0);
    until("both to end", || f.job.background_running() == 0).await;
}

#[tokio::test]
async fn ending_a_prepared_run_joins_its_helpers_before_the_folder_is_given_back() {
    let provider = Gated::start();
    let (f, notes) = job("bg-end-prepared", &provider, "", true).await;
    f.job.start_background_helper("one").await.unwrap();
    // The one note `stop_background` says is the join's end: the folder's lease
    // must still be held when it is said, and gone once the run has ended.
    let held = Arc::new(Mutex::new(Vec::new()));
    let (seen, job) = (Arc::clone(&held), Arc::clone(&f.job));
    f.job.deliver_background_through(Arc::new(move |_| {
        seen.lock().unwrap().push(job.folder_lease_held());
    }));
    tokio::time::timeout(RUN, f.job.end_prepared_run())
        .await
        .expect("ending does not wait for the helper to finish")
        .ok();
    assert_eq!(f.job.background_running(), 0);
    assert_eq!(f.job.background_rows()[0].state, HelperState::Stopped);
    let held = held.lock().unwrap();
    assert!(!held.is_empty(), "the join was said: {notes:?}");
    assert!(held.iter().all(|held| *held != Some(false)), "{held:?}");
    assert_ne!(
        f.job.folder_lease_held(),
        Some(true),
        "the lease is given back"
    );
}
