//! `saya run` is a job: the goal and `--allow` scopes lower onto the same
//! start `saya start` takes, so the work is listed, shown and bounded like any
//! other job and no run directory is created. Driven through the real binary
//! against a scripted provider (`job_paths_e2e` is the recipe).

#[path = "job_apply_e2e/diagnostics.rs"]
#[allow(dead_code)]
mod diagnostics;
#[path = "job_paths_e2e/harness.rs"]
#[allow(dead_code)]
mod harness;
#[path = "job_apply_e2e/provider.rs"]
#[allow(dead_code)]
mod provider;
#[path = "job_apply_e2e/support.rs"]
#[allow(dead_code)]
mod support;

use harness::{command, fixture, job_json, result_document, text};
use provider::{Round, scripted};
use std::path::Path;

const NOTE: &str = "saya run now starts a job; see saya job list";

/// `saya run <args>` with the runs root pointed inside the scratch tree, so a
/// run directory created anywhere would be seen.
fn run(root: &Path, repo: &Path, provider: &str, args: &[&str]) -> std::process::Output {
    let mut full = vec!["--format", "ndjson"];
    full.extend(args);
    command(root, repo, provider, &full)
        .env("SAYA_RUNS_DIR", root.join("runs"))
        .output()
        .expect("saya starts")
}

fn write_call(path: &'static str) -> provider::RoundFn {
    Box::new(move |_| Round::Tool {
        name: "write",
        arguments: serde_json::json!({"path": path, "content": "from the job\n"}),
    })
}

#[test]
fn a_run_starts_a_job_that_job_list_shows_and_creates_no_run_directory() {
    let (root, repo) = fixture("run-job-list");
    let (provider, _) = scripted(vec![Box::new(|_| Round::Text("nothing to change"))]);
    let output = run(
        &root,
        &repo,
        &provider,
        &["run", "look around", "--allow", "none"],
    );
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "stdout={stdout} stderr={stderr}");
    assert!(stderr.contains(NOTE), "the one-line note: {stderr}");
    assert_eq!(result_document(&stdout)["outcome"]["state"], "completed");

    let listed = job_json(&root, &repo, &provider, &["job", "list"]);
    assert_eq!(listed["jobs"].as_array().unwrap().len(), 1, "{listed}");
    assert!(
        !root.join("runs").exists(),
        "no run directory is created for a new run"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn allow_none_is_a_read_only_job() {
    let (root, repo) = fixture("run-job-none");
    let (provider, _) = scripted(vec![
        write_call("note.txt"),
        Box::new(|_| Round::Text("could not write")),
    ]);
    let output = run(
        &root,
        &repo,
        &provider,
        &["run", "write a note", "--allow", "none"],
    );
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "stdout={stdout} stderr={stderr}");
    assert!(
        !repo.join("note.txt").exists(),
        "a read-only job writes nothing"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn workspace_write_lets_the_job_write() {
    let (root, repo) = fixture("run-job-write");
    let (provider, _) = scripted(vec![
        write_call("note.txt"),
        Box::new(|_| Round::Text("wrote it")),
    ]);
    let output = run(
        &root,
        &repo,
        &provider,
        &["run", "write a note", "--allow", "workspace-write"],
    );
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "stdout={stdout} stderr={stderr}");
    assert!(repo.join("note.txt").exists(), "the job's write landed");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_fetch_scope_advertises_web_fetch_to_a_read_only_job() {
    let (root, repo) = fixture("run-job-fetch");
    let (provider, bodies) = scripted(vec![Box::new(|_| Round::Text("done"))]);
    let output = run(
        &root,
        &repo,
        &provider,
        &[
            "run",
            "summarise the page",
            "--allow",
            "fetch:https+example.com",
        ],
    );
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "stdout={stdout} stderr={stderr}");
    let first = bodies.lock().unwrap()[0].clone();
    assert!(first.contains("web_fetch"), "the scope offers the tool");
    assert!(!first.contains("\"name\":\"write\""), "and no write tool");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_unmapped_budget_is_refused_with_the_job_key_to_use() {
    let (root, repo) = fixture("run-job-budget");
    let (provider, bodies) = scripted(vec![Box::new(|_| Round::Text("never"))]);
    let output = run(
        &root,
        &repo,
        &provider,
        &["run", "x", "--allow", "none", "--budget", "tool-calls=5"],
    );
    let (_, stderr) = text(&output);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(
        stderr.contains("tool_calls") && stderr.contains("[limits.job]"),
        "{stderr}"
    );
    assert!(bodies.lock().unwrap().is_empty(), "no model request");
    let listed = job_json(&root, &repo, &provider, &["job", "list"]);
    assert!(listed["jobs"].as_array().unwrap().is_empty(), "{listed}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_run_without_declared_scopes_does_not_start() {
    let (root, repo) = fixture("run-job-unstated");
    let (provider, bodies) = scripted(vec![Box::new(|_| Round::Text("never"))]);
    let output = run(&root, &repo, &provider, &["run", "x"]);
    let (_, stderr) = text(&output);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("--allow"), "{stderr}");
    assert!(bodies.lock().unwrap().is_empty(), "no model request");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_run_never_takes_bypass() {
    let (root, repo) = fixture("run-job-bypass");
    let (provider, bodies) = scripted(vec![Box::new(|_| Round::Text("never"))]);
    let output = run(
        &root,
        &repo,
        &provider,
        &["--approval-mode", "bypass", "run", "x", "--allow", "none"],
    );
    let (_, stderr) = text(&output);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("bypass is a session mode"), "{stderr}");
    assert!(bodies.lock().unwrap().is_empty(), "no model request");
    let _ = std::fs::remove_dir_all(&root);
}
