//! `saya -p --json-schema`: the final answer is a JSON value that matches the
//! stated schema, with one bounded repair turn, a distinct exit code when it
//! still does not, and no change to a request made without the flag.
#![cfg(unix)]

#[path = "oneshot_schema/provider.rs"]
mod provider;
#[path = "oneshot_ndjson/support.rs"]
mod support;

use provider::scripted;
use serde_json::Value;
use support::{repository, saya, temp_root, text};

const SCHEMA: &str = r#"{"type":"object","properties":{"n":{"type":"integer"}},"required":["n"],"additionalProperties":false}"#;

/// Runs `saya -p` over the scripted replies; returns code, stdout, stderr and
/// the request bodies the provider saw.
fn run(replies: Vec<&'static str>, extra: &[&str]) -> (i32, String, String, Vec<String>) {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let root = temp_root(&format!(
        "schema-{}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let repo = repository(&root);
    let provider = scripted(replies);
    let mut args = vec!["--approval-mode", "bypass"];
    args.extend_from_slice(extra);
    args.extend(["-p", "count the files"]);
    let output = saya(&root, &repo, &provider.address, &args);
    let (stdout, stderr) = text(&output);
    let bodies = provider.bodies.lock().unwrap().clone();
    let _ = std::fs::remove_dir_all(&root);
    (output.status.code().unwrap_or(-1), stdout, stderr, bodies)
}

fn result(stdout: &str) -> Value {
    serde_json::from_str(stdout.trim()).unwrap_or_else(|error| panic!("{error}: {stdout}"))
}

#[test]
fn a_matching_answer_is_structured_on_the_first_try() {
    let (code, stdout, stderr, bodies) = run(
        vec!["```json\n{\"n\": 3}\n```"],
        &["--format", "json", "--json-schema", SCHEMA],
    );
    assert_eq!(code, 0, "{stdout} {stderr}");
    assert_eq!(result(&stdout)["structured"], serde_json::json!({"n": 3}));
    assert_eq!(bodies.len(), 1, "no repair turn was needed");
    assert!(
        bodies[0].contains("JSON Schema"),
        "the turn states the schema"
    );
}

#[test]
fn a_mismatch_gets_one_repair_turn_that_can_succeed() {
    let (code, stdout, stderr, bodies) = run(
        vec!["{\"n\": \"three\"}", "{\"n\": 3}"],
        &["--format", "json", "--json-schema", SCHEMA],
    );
    assert_eq!(code, 0, "{stdout} {stderr}");
    assert_eq!(result(&stdout)["structured"], serde_json::json!({"n": 3}));
    assert_eq!(bodies.len(), 2);
    assert!(
        bodies[1].contains("$.n"),
        "the repair quotes the error path"
    );
}

#[test]
fn a_failed_repair_exits_seven_with_the_errors() {
    let (code, stdout, _, bodies) = run(
        vec!["{\"n\": \"x\"}", "{\"m\": 1}"],
        &["--format", "json", "--json-schema", SCHEMA],
    );
    assert_eq!(code, 7, "{stdout}");
    let value = result(&stdout);
    assert_eq!(value["exit_code"], 7);
    assert_eq!(value["subtype"], "error_structured_output");
    assert!(value["structured"].is_null());
    assert!(!value["structured_errors"].as_array().unwrap().is_empty());
    assert_eq!(bodies.len(), 2, "exactly one repair turn");
}

#[test]
fn text_format_prints_only_the_json_value() {
    let (code, stdout, _, _) = run(
        vec!["Here you go:\n```json\n{\"n\": 3}\n```"],
        &["--json-schema", SCHEMA],
    );
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "{\"n\":3}");
}

#[test]
fn a_bad_schema_is_a_usage_error_before_anything_runs() {
    let root = temp_root("schema-bad");
    let repo = repository(&root);
    let provider = scripted(vec![]);
    for bad in [
        "[1]",
        "{not json",
        "/no/such/schema.json",
        r#"{"oneOf":[]}"#,
    ] {
        let args = ["--json-schema", bad, "-p", "count"];
        let output = saya(&root, &repo, &provider.address, &args);
        let (_, stderr) = text(&output);
        assert_eq!(output.status.code(), Some(2), "{bad}: {stderr}");
        assert!(stderr.contains("--json-schema"), "{bad}: {stderr}");
    }
    assert!(
        provider.bodies.lock().unwrap().is_empty(),
        "nothing started"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_run_without_the_flag_sends_the_task_unchanged() {
    let (code, _, _, plain) = run(vec!["{\"n\": 1}"], &[]);
    let (_, _, _, flagged) = run(vec!["{\"n\": 1}"], &["--json-schema", SCHEMA]);
    assert_eq!(code, 0);
    let plain: Value = serde_json::from_str(&plain[0]).unwrap();
    let flagged: Value = serde_json::from_str(&flagged[0]).unwrap();
    // The system prompt and the tool list carry nothing of the flag.
    assert_eq!(plain["messages"][0], flagged["messages"][0]);
    assert_eq!(plain["tools"], flagged["tools"]);
    let user = |body: &Value| body["messages"][1]["content"].as_str().unwrap().to_owned();
    assert!(
        user(&plain).ends_with("\n\ncount the files"),
        "task unchanged"
    );
    assert!(!user(&plain).contains("JSON Schema"));
    assert!(user(&flagged).contains("count the files\n\nFinish with a final answer"));
}
