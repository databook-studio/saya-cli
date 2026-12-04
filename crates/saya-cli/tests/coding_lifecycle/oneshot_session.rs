//! `saya -p` on the session engine: the same scripted transcript through the
//! job's one-call run and through the session engine gives the same result
//! object, the same tool calls and the same request bytes — the engine moved,
//! what the model is sent did not.

use super::provider::Provider;
use super::support::Fixture;
use saya_agent::{CancellationToken, NoopEventSink};
use saya_cli::{
    CodingApplication, NativeCodingJob, OneShotMode, OneShotRequest, OneShotResult, launch_plan,
    oneshot_finish, oneshot_start,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

const TASK: &str = "answer after the refused calls";

/// Ids of one length, so the request bodies of the two runs compare directly.
const OLD: &str = "session-engine-aa";
const NEW: &str = "session-engine-bb";

/// The fixtures name their folders by label and instant: runs that share the
/// two labels above take turns instead of racing for one folder name.
static TURNS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

enum Driver {
    OneCall,
    Session,
}

struct Ran {
    result: OneShotResult,
    bodies: Vec<String>,
}

async fn start(fixture: &Fixture, id: &str) -> Arc<NativeCodingJob> {
    let plan = launch_plan(OneShotMode::ReadOnly, &[], false).expect("read-only plans");
    oneshot_start(
        &fixture.application,
        OneShotRequest {
            task: TASK.to_owned(),
            job_id: Some(id.to_owned()),
            write_paths: vec![],
            mode: OneShotMode::ReadOnly,
        },
        &plan,
        CancellationToken::new(),
    )
    .await
    .expect("the job starts")
}

async fn finish(
    application: &Arc<CodingApplication>,
    job: &Arc<NativeCodingJob>,
    result: Result<saya_agent::AgentOutput, saya_cli::CodingError>,
    started: Instant,
) -> OneShotResult {
    oneshot_finish(application, job, result, started.elapsed()).await
}

async fn run_with(driver: Driver, id: &str) -> Ran {
    let provider = Provider::parity();
    provider.release();
    let fixture = Fixture::in_place_git_with_endpoint(id, &provider.endpoint).await;
    let job = start(&fixture, id).await;
    let started = Instant::now();
    let output = match driver {
        Driver::OneCall => job.run(&NoopEventSink).await,
        Driver::Session => job.run_as_session(Arc::new(NoopEventSink)).await,
    };
    let result = finish(&fixture.application, &job, output, started).await;
    let bodies = provider.bodies.lock().unwrap().clone();
    Ran { result, bodies }
}

/// The result object without what two runs never share: their timings, their
/// usage clocks and the id they were given.
fn stable(value: &Value, id: &str) -> Value {
    let mut value = value.clone();
    let object = value.as_object_mut().expect("the result is an object");
    for key in ["duration_ms", "duration_api_ms"] {
        object.remove(key);
    }
    if let Some(usage) = object.get_mut("usage").and_then(Value::as_object_mut) {
        usage.retain(|key, _| key == "requests" || key == "input_tokens");
    }
    object.remove("outcome");
    json!(value.to_string().replace(id, "<id>"))
}

/// A request body with the id and the digest of the id-bound plan masked: the
/// two are the only bytes that follow the job's name.
fn masked(body: &str) -> String {
    let body = body.replace(NEW, OLD);
    let key = "plan_sha256\\\":\\\"";
    let mut out = String::with_capacity(body.len());
    let mut rest = body.as_str();
    while let Some(at) = rest.find(key) {
        let end = at + key.len();
        out.push_str(&rest[..end]);
        out.push_str(&"0".repeat(64));
        rest = &rest[end + 64..];
    }
    out.push_str(rest);
    out
}

fn tool_names(bodies: &[String]) -> Vec<String> {
    bodies
        .iter()
        .map(|body| {
            let value: Value = serde_json::from_str(body).expect("a request body is JSON");
            value["tools"]
                .as_array()
                .map(|tools| {
                    tools
                        .iter()
                        .map(|tool| {
                            tool["function"]["name"]
                                .as_str()
                                .or_else(|| tool["name"].as_str())
                                .unwrap_or("?")
                                .to_owned()
                        })
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default()
        })
        .collect()
}

#[tokio::test]
async fn the_session_engine_runs_the_same_transcript_with_the_same_result() {
    let _turn = TURNS.lock().await;
    let old = run_with(Driver::OneCall, OLD).await;
    let new = run_with(Driver::Session, NEW).await;

    assert_eq!(
        old.result.value["subtype"], "success",
        "{}",
        old.result.value
    );
    assert_eq!(
        new.result.value["subtype"], "success",
        "{}",
        new.result.value
    );
    assert_eq!(new.result.exit_code, old.result.exit_code);
    assert_eq!(
        stable(&new.result.value, NEW),
        stable(&old.result.value, OLD),
        "the result object is the same"
    );
    assert_eq!(
        new.result.value["job_id"], new.result.value["session_id"],
        "job_id stays an alias of session_id"
    );
    assert_eq!(new.result.value["job_id"], NEW);
    assert_eq!(
        tool_names(&new.bodies),
        tool_names(&old.bodies),
        "the same tool list on every request"
    );
}

#[tokio::test]
async fn the_session_engine_sends_no_more_request_bytes_or_turns() {
    let _turn = TURNS.lock().await;
    let old = run_with(Driver::OneCall, OLD).await;
    let new = run_with(Driver::Session, NEW).await;

    assert!(
        !old.bodies.is_empty(),
        "the scripted run reached the provider"
    );
    assert_eq!(
        new.bodies.len(),
        old.bodies.len(),
        "the turn count did not grow"
    );
    for (turn, (after, before)) in new.bodies.iter().zip(&old.bodies).enumerate() {
        println!("request {turn}: {} -> {} bytes", before.len(), after.len());
        assert!(
            after.len() <= before.len(),
            "request {turn} grew: {} -> {} bytes",
            before.len(),
            after.len()
        );
        assert!(
            masked(after) == masked(before),
            "request {turn} is byte-identical apart from the id-derived plan digest"
        );
    }
}

/// A job the budget stops ends the same way on the session engine: the same
/// subtype and exit code, and the failure the owner recorded.
#[tokio::test]
async fn the_session_engine_ends_a_budget_stopped_job_the_same_way() {
    let _turn = TURNS.lock().await;
    let mut seen = Vec::new();
    for (driver, id) in [(Driver::OneCall, OLD), (Driver::Session, NEW)] {
        let provider = Provider::repeated_status();
        let fixture = Fixture::in_place_git_with_endpoint(id, &provider.endpoint).await;
        let mut runtime = fixture.runtime.clone();
        runtime.resolved.limits.job.logical_requests =
            saya_config::BudgetLimit::Finite(std::num::NonZeroU64::new(1).unwrap());
        let application = CodingApplication::open_in_place(
            runtime,
            fixture.store.clone(),
            &fixture.repository,
            &fixture.root.join("coding"),
            &fixture.git,
            &fixture.program_dir,
            &CancellationToken::new(),
        )
        .await
        .expect("the capped application opens in place");
        let plan = launch_plan(OneShotMode::ReadOnly, &[], false).expect("read-only plans");
        let job = oneshot_start(
            &application,
            OneShotRequest {
                task: "read until the backstop stops the job".to_owned(),
                job_id: Some(id.to_owned()),
                write_paths: vec![],
                mode: OneShotMode::ReadOnly,
            },
            &plan,
            CancellationToken::new(),
        )
        .await
        .expect("the job starts");
        let started = Instant::now();
        let output = match driver {
            Driver::OneCall => job.run(&NoopEventSink).await,
            Driver::Session => job.run_as_session(Arc::new(NoopEventSink)).await,
        };
        let result = finish(&application, &job, output, started).await;
        seen.push((
            result.value["subtype"].clone(),
            result.value["failure_class"].clone(),
            result.exit_code,
        ));
    }
    assert_eq!(seen[1].0, "error_max_turns", "{seen:?}");
    assert_eq!(seen[1].2, 5, "{seen:?}");
    assert_eq!(
        seen[1], seen[0],
        "the failure reads the same on both engines"
    );
}

/// A run whose provider cannot be reached fails with the engine's own error on
/// either driver: the same subtype, failure class and exit code.
#[tokio::test]
async fn the_session_engine_reports_a_provider_failure_as_the_one_call_run_does() {
    let _turn = TURNS.lock().await;
    let mut seen = Vec::new();
    for (driver, id) in [(Driver::OneCall, OLD), (Driver::Session, NEW)] {
        let fixture = Fixture::in_place_git_with_endpoint(id, "http://127.0.0.1:1").await;
        let job = start(&fixture, id).await;
        let started = Instant::now();
        let output = match driver {
            Driver::OneCall => job.run(&NoopEventSink).await,
            Driver::Session => job.run_as_session(Arc::new(NoopEventSink)).await,
        };
        assert!(output.is_err(), "the unreachable provider fails the run");
        let result = finish(&fixture.application, &job, output, started).await;
        seen.push((
            result.value["subtype"].clone(),
            result.value["failure_class"].clone(),
            result.exit_code,
        ));
    }
    assert_eq!(seen[1].2, 5, "{seen:?}");
    assert_ne!(seen[1].1, serde_json::Value::Null, "{seen:?}");
    assert_eq!(
        seen[1], seen[0],
        "the failure reads the same on both engines"
    );
}
