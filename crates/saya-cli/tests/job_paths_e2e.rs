//! Job paths beyond apply, through the real binary: start, inspect, follow-up,
//! cancel, resume, and the in-place lease. Every path runs on every platform
//! the CI matrix covers; the capability table in `docs/commands.md` names what
//! these prove on Windows.

#[path = "job_apply_e2e/diagnostics.rs"]
#[allow(dead_code)]
mod diagnostics;
#[path = "job_paths_e2e/harness.rs"]
mod harness;
#[path = "job_paths_e2e/live.rs"]
mod live;
#[path = "job_apply_e2e/provider.rs"]
#[allow(dead_code)]
mod provider;
#[path = "job_apply_e2e/support.rs"]
#[allow(dead_code)]
mod support;

use harness::{edit_check_delegate, fixture, job_json, saya, start_in_place, text};
use provider::{Round, scripted};

const TASK: &str = "fix add, check it, and delegate a note";

#[test]
fn a_started_job_is_listed_shown_exported_and_accepted() {
    let (root, repo) = fixture("inspect");
    let (provider, _) = scripted(edit_check_delegate("job done"));
    let outcome = start_in_place(&root, &repo, &provider, "j1", TASK);
    assert_eq!(outcome["outcome"]["state"], "completed", "{outcome}");

    let listed = job_json(&root, &repo, &provider, &["job", "list"]);
    assert_eq!(
        listed["jobs"][0]["state"], "completed",
        "the job is listed: {listed}"
    );
    let shown = job_json(&root, &repo, &provider, &["job", "show", "j1"]);
    assert_eq!(shown["children"][0]["agent_id"], "child-a", "{shown}");
    let sequence = shown["completions"][0]["sequence"].as_u64().unwrap();
    assert_eq!(shown["completions"][0]["acknowledged"], false, "{shown}");

    let events = job_json(&root, &repo, &provider, &["job", "events", "j1"]);
    assert!(!events["events"].as_array().unwrap().is_empty(), "{events}");
    let exported = job_json(&root, &repo, &provider, &["job", "export", "j1"]);
    assert_eq!(exported["answers_are_evidence"], false, "{exported}");
    let worktrees = job_json(&root, &repo, &provider, &["job", "worktrees", "j1"]);
    assert_eq!(worktrees["mode"], "in_place", "{worktrees}");
    let doctor = job_json(&root, &repo, &provider, &["job", "doctor"]);
    assert_eq!(doctor["mode"], "in_place", "{doctor}");

    let accepted = job_json(
        &root,
        &repo,
        &provider,
        &["job", "accept", "j1", &sequence.to_string()],
    );
    assert_eq!(accepted["authority"], "none", "{accepted}");
    let notes = job_json(&root, &repo, &provider, &["job", "notes", "j1"]);
    assert_eq!(notes["authority"], "none", "{notes}");
    let _ = std::fs::remove_dir_all(&root);
}

/// A follow-up the way a script spells it; the raw output.
fn follow_up(
    root: &std::path::Path,
    repo: &std::path::Path,
    provider: &str,
    sequence: u64,
) -> std::process::Output {
    saya(
        root,
        repo,
        provider,
        &[
            "--format",
            "json",
            "--approval-mode",
            "bypass",
            "follow-up",
            "j1",
            "child-a",
            "--expected-completion-sequence",
            &sequence.to_string(),
            "write the second note",
            "--approve",
        ],
    )
}

#[test]
fn a_follow_up_on_an_in_place_job_names_the_session_as_the_way_to_work() {
    let (root, repo) = fixture("follow-up-refused");
    let (first, _) = scripted(edit_check_delegate("job done"));
    start_in_place(&root, &repo, &first, "j1", TASK);
    let shown = job_json(&root, &repo, &first, &["job", "show", "j1"]);
    let sequence = shown["completions"][0]["sequence"].as_u64().unwrap();

    let (second, bodies) = scripted(vec![Box::new(|_| Round::Text("never asked"))]);
    let output = follow_up(&root, &repo, &second, sequence);
    let (stdout, stderr) = text(&output);
    assert!(!output.status.success(), "{stdout} {stderr}");
    for needed in ["in place", "message in the session", "--checkout"] {
        assert!(
            stderr.contains(needed),
            "the refusal says {needed:?}: {stderr}"
        );
    }
    assert!(
        !stderr.contains("plain folder"),
        "a Git folder is not called plain: {stderr}"
    );
    assert!(
        bodies.lock().unwrap().is_empty(),
        "no model request was made"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_follow_up_on_a_checkout_job_runs_a_completed_helper_again() {
    let (root, repo) = fixture("follow-up-managed");
    std::fs::create_dir_all(root.join("config/saya")).unwrap();
    std::fs::write(
        root.join("config/saya/config.toml"),
        "[job]\nroot_mode = \"managed\"\n",
    )
    .unwrap();
    let (first, _) = scripted(edit_check_delegate("job done"));
    let started = saya(
        &root,
        &repo,
        &first,
        &[
            "--format",
            "ndjson",
            "--approval-mode",
            "bypass",
            "start",
            "j1",
            TASK,
            "--write",
            ".",
            "--approve",
            "--managed",
        ],
    );
    let (out, err) = text(&started);
    assert!(
        started.status.success(),
        "{out} {err}\n{}",
        diagnostics::dump(&root)
    );
    let shown = job_json(&root, &repo, &first, &["job", "show", "j1"]);
    let sequence = shown["completions"][0]["sequence"].as_u64().unwrap();

    let (second, bodies) = scripted(vec![
        Box::new(|_| Round::Tool {
            name: "write",
            arguments: serde_json::json!({"path": "again.txt", "content": "second pass\n"}),
        }),
        Box::new(|_| Round::Text("second pass done")),
    ]);
    let output = follow_up(&root, &repo, &second, sequence);
    let (stdout, stderr) = text(&output);
    assert!(
        output.status.success(),
        "the follow-up runs: stdout={stdout} stderr={stderr}\nrequests={}\n{}",
        bodies.lock().unwrap().len(),
        diagnostics::dump(&root)
    );
    let document = harness::result_document(&stdout);
    assert_eq!(document["answer"], "second pass done", "{document}");
    assert_eq!(document["follow_up"]["agent_id"], "child-a", "{document}");
    let shown = job_json(&root, &repo, &second, &["job", "show", "j1"]);
    let changed = shown["outcome"]["changed_paths"].to_string();
    assert!(changed.contains("again.txt"), "the second note: {changed}");
    let _ = std::fs::remove_dir_all(&root);
}
