//! `saya -p` is a session: it names one, records it, and resumes one by id the
//! way the interactive surfaces do. The result object keeps `job_id` as an
//! alias of `session_id`.
#![cfg(unix)]

#[path = "headless_session/provider.rs"]
mod provider;
#[path = "oneshot_ndjson/support.rs"]
mod support;

use provider::answering;
use serde_json::Value;
use std::path::Path;
use support::{repository, saya, temp_root, text};

fn run_json(
    root: &Path,
    repo: &Path,
    address: &str,
    task: &str,
    extra: &[&str],
) -> (i32, Value, String) {
    let mut args = vec!["--format", "json"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&["-p", task]);
    let output = saya(root, repo, address, &args);
    let (stdout, stderr) = text(&output);
    let value = serde_json::from_str::<Value>(stdout.trim()).unwrap_or(Value::Null);
    (output.status.code().unwrap_or(-1), value, stderr)
}

fn record(root: &Path, id: &str) -> Value {
    let path = root.join("sessions").join(format!("{id}.json"));
    let bytes = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("the session record {} reads: {error}", path.display()));
    serde_json::from_slice(&bytes).expect("the record is JSON")
}

/// A fresh run is a session: its id is the result's `session_id`, `job_id`
/// stays its alias, and the record names the run it belongs to.
#[test]
fn a_headless_run_records_a_session_and_keeps_the_job_id_alias() {
    let root = temp_root("record");
    let repo = repository(&root);
    let provider = answering(vec!["first answer"]);
    let (code, result, stderr) = run_json(&root, &repo, &provider.address, "first question", &[]);

    assert_eq!(code, 0, "the run completes: {result} {stderr}");
    let session = result["session_id"]
        .as_str()
        .expect("the result states its session");
    assert_eq!(
        result["job_id"], result["session_id"],
        "job_id is an alias: {result}"
    );
    let saved = record(&root, session);
    assert_eq!(saved["turns"][0]["user"], "first question", "{saved}");
    assert_eq!(saved["turns"][0]["assistant"], "first answer", "{saved}");
    assert_eq!(
        saved["run"]["job"], session,
        "the record links its run: {saved}"
    );
}

/// `--resume <id>` continues the session: the earlier conversation reaches the
/// model, the result names the same session, and the record gains the turn.
#[test]
fn a_headless_run_resumes_a_session_by_id() {
    let root = temp_root("resume");
    let repo = repository(&root);
    let first = answering(vec!["first answer"]);
    let (_, result, _) = run_json(&root, &repo, &first.address, "first question", &[]);
    let id = result["session_id"]
        .as_str()
        .expect("a session id")
        .to_owned();

    let second = answering(vec!["second answer"]);
    let (code, resumed, stderr) = run_json(
        &root,
        &repo,
        &second.address,
        "second question",
        &["--resume", &id],
    );

    assert_eq!(code, 0, "the resume completes: {resumed} {stderr}");
    assert_eq!(resumed["session_id"], id.as_str(), "{resumed}");
    assert_eq!(resumed["result"], "second answer", "{resumed}");
    let bodies = second.bodies.lock().unwrap();
    let body = bodies.first().expect("the model was asked");
    assert!(
        body.contains("first question") && body.contains("first answer"),
        "the earlier turns reach the model: {body}"
    );
    let saved = record(&root, &id);
    assert_eq!(saved["turns"].as_array().map(Vec::len), Some(2), "{saved}");
    assert_eq!(saved["turns"][1]["user"], "second question", "{saved}");
}

/// A session id nobody saved is refused as a usage error, before any run.
#[test]
fn resuming_an_unknown_session_is_refused() {
    let root = temp_root("unknown");
    let repo = repository(&root);
    let provider = answering(vec![]);
    let output = saya(
        &root,
        &repo,
        &provider.address,
        &["--resume", "no-such-session", "-p", "a task"],
    );
    let (stdout, stderr) = text(&output);
    assert_eq!(output.status.code(), Some(2), "{stdout} {stderr}");
    assert!(
        format!("{stdout}{stderr}").contains("not found"),
        "the refusal says the session was not found: {stdout} {stderr}"
    );
}

/// The record a headless run leaves is the interactive surfaces' own: a scripted
/// interactive turn resumes it and the earlier conversation reaches the model.
#[test]
fn an_interactive_turn_resumes_a_headless_session() {
    let root = temp_root("interactive");
    let repo = repository(&root);
    let first = answering(vec!["first answer"]);
    let (_, result, _) = run_json(&root, &repo, &first.address, "first question", &[]);
    let id = result["session_id"]
        .as_str()
        .expect("a session id")
        .to_owned();

    let turn = root.join("turn.txt");
    std::fs::write(&turn, "second question").unwrap();
    let second = answering(vec!["second answer", "unused"]);
    let output = saya(
        &root,
        &repo,
        &second.address,
        &["--resume", &id, "--turn-file", turn.to_str().unwrap()],
    );
    let (stdout, stderr) = text(&output);
    assert!(
        output.status.success(),
        "the resumed turn runs: {stdout} {stderr}"
    );
    let bodies = second.bodies.lock().unwrap();
    let body = bodies.first().expect("the model was asked");
    assert!(
        body.contains("first question") && body.contains("first answer"),
        "the headless turns reach the interactive run: {body}"
    );
}

/// A folder that cannot root an in-place job (the home directory) is no reason
/// to refuse the task: the run has no workspace there, as a session has none,
/// and still answers.
#[test]
fn a_headless_run_answers_where_a_session_has_no_workspace() {
    let root = temp_root("noworkspace");
    let _repo = repository(&root);
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let provider = answering(vec!["an answer without files"]);
    let (code, result, stderr) = run_json(&root, &home, &provider.address, "say something", &[]);

    assert_eq!(code, 0, "the run completes: {result} {stderr}");
    assert_eq!(result["result"], "an answer without files", "{result}");
    let bodies = provider.bodies.lock().unwrap();
    let body = bodies.first().expect("the model was asked");
    assert!(
        !body.contains("\"name\":\"write\"") && !body.contains("\"name\":\"shell\""),
        "a run with no workspace is offered no file-changing or shell tool: {body}"
    );
}

/// A run that failed is still a turn of its session: resuming it shows the
/// model the request and that it was not finished.
#[test]
fn a_failed_headless_run_is_remembered_by_the_resumed_one() {
    let root = temp_root("failed");
    let repo = repository(&root);
    let gone = answering(Vec::new());
    let id = "failed-then-resumed";
    let (code, result, stderr) = run_json(
        &root,
        &repo,
        &gone.address,
        "first question",
        &["--job-id", id],
    );
    assert_ne!(code, 0, "the run fails: {result} {stderr}");
    let saved = record(&root, id);
    assert_eq!(saved["turns"][0]["user"], "first question", "{saved}");
    assert_eq!(saved["turns"][0]["ended"]["how"], "failed", "{saved}");

    let second = answering(vec!["second answer"]);
    let (code, resumed, stderr) = run_json(
        &root,
        &repo,
        &second.address,
        "try again",
        &["--resume", id],
    );
    assert_eq!(code, 0, "{resumed} {stderr}");
    let body = second.bodies.lock().unwrap()[0].clone();
    assert!(body.contains("first question"), "{body}");
    assert!(body.contains("not finished"), "{body}");
}

/// A document the task names goes with the message as text; the record and
/// every file of the run keep its name only.
#[test]
fn a_headless_run_reads_the_document_its_task_names() {
    let root = temp_root("document");
    let repo = repository(&root);
    let bytes = include_bytes!("../src/documents/reader/pdf/corpus/h01-plain.pdf");
    std::fs::write(repo.join("plan.pdf"), bytes).unwrap();
    let truth = include_str!("../src/documents/reader/pdf/corpus/h01-plain.txt");
    let words = truth.lines().next().expect("a line of text").trim();
    let provider = answering(vec!["read it"]);
    let task = "sum up @plan.pdf and @gone.pdf";
    let (code, result, stderr) = run_json(&root, &repo, &provider.address, task, &[]);
    assert_eq!(code, 0, "the run completes: {result} {stderr}");
    let body = provider.bodies.lock().unwrap()[0].clone();
    assert!(body.contains(words), "{words}: {body}");
    assert!(body.contains("read_attachment"), "{body}");
    assert!(stderr.contains("not attached: gone.pdf"), "{stderr}");
    let saved = record(&root, result["session_id"].as_str().unwrap());
    let user = saved["turns"][0]["user"].as_str().unwrap();
    assert!(user.starts_with(task), "{user}");
    assert!(
        user.contains("plan.pdf (attached document, 1 page)"),
        "{user}"
    );
    assert!(!saved.to_string().contains(words), "{saved}");
}
