//! `/review` through the real binary over a scripted provider: one operation, an
//! ordinary model turn. The built-in prompt rides only the request the user
//! asked for, the turn runs read-only (a write the model attempts is refused),
//! and the session's mode is exactly what it was once the turn is over.
#![cfg(unix)]

#[path = "chat_session_line_e2e/support.rs"]
#[allow(dead_code, unused_imports)] // shared setup: this binary uses part of it
mod support;

use std::path::Path;
use std::time::Duration;

use support::harness::wait_for_stream_count;
use support::{ANSWER, ScriptStep, config, server, spawn_child_with_config_extra, tool_results};

/// A phrase only the built-in prompt carries.
const MARKER: &str = "Review the working changes";

/// A model call to the file tool: the write a review must not make.
fn write(path: &str) -> ScriptStep {
    ScriptStep::ToolCall {
        name: "write".into(),
        arguments: serde_json::json!({"path": path, "content": "written\n"}),
    }
}

/// Makes the child's working folder a git checkout, as a user's would be.
fn make_git(folder: &Path) {
    let status = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(folder)
        .status()
        .expect("git starts");
    assert!(status.success());
}

fn settled(child: &support::harness::SpawnedChild, turns: usize) {
    wait_for_stream_count(
        &child.stdout_buf,
        ANSWER.as_bytes(),
        "the answer",
        turns,
        Duration::from_secs(60),
    );
}

/// The review turn is read-only and the mode is back afterwards: the write the
/// model attempts during `/review` is refused and lands nothing, and the same
/// write in the next turn runs, because `accept-edits` is the session's mode
/// again.
#[test]
fn the_review_turn_refuses_a_write_and_the_mode_returns() {
    let mut mock = server(vec![
        write("during_review.txt"),
        ScriptStep::Natural,
        write("after_review.txt"),
        ScriptStep::Natural,
    ]);
    let mut child = spawn_child_with_config_extra(
        &mock.address,
        &config(60),
        "review-readonly",
        &["--mode", "accept-edits"],
    );
    let folder = child.config_root().join("cwd");
    make_git(&folder);
    child.send(b"/review focus on error handling\n");
    settled(&child, 1);
    assert!(
        !folder.join("during_review.txt").exists(),
        "the review turn wrote a file"
    );
    child.send(b"now write the file\n");
    settled(&child, 2);
    let landed = folder.join("after_review.txt").exists();
    child.send(b"/exit\n");
    child.finish();
    mock.join();

    let bodies = mock.bodies.lock().unwrap().clone();
    assert!(bodies[0].contains(MARKER), "the prompt is the message");
    assert!(
        bodies[0].contains("focus on error handling"),
        "the guidance is appended"
    );
    assert!(
        !tool_results(&mock)[0].is_empty(),
        "the refused call still answered the model"
    );
    assert!(
        landed,
        "the mode did not return: the next turn's write was refused"
    );
}

/// A normal turn never carries the prompt: it is sent only when typed.
#[test]
fn a_normal_turn_does_not_carry_the_review_prompt() {
    let mut mock = server(vec![ScriptStep::Natural]);
    let mut child = spawn_child_with_config_extra(&mock.address, &config(60), "review-absent", &[]);
    child.send(b"what is in this folder\n");
    settled(&child, 1);
    child.send(b"/exit\n");
    child.finish();
    mock.join();
    let bodies = mock.bodies.lock().unwrap().clone();
    assert!(!bodies[0].contains(MARKER), "nothing rides other requests");
}

/// A folder that is not a git checkout is refused in one line and the model is
/// never asked.
#[test]
fn review_outside_a_git_workspace_asks_nothing() {
    let mut mock = server(vec![ScriptStep::Natural]);
    let mut child = spawn_child_with_config_extra(&mock.address, &config(60), "review-nogit", &[]);
    child.send(b"/review\n");
    wait_for_stream_count(
        &child.stderr_buf,
        b"/review needs",
        "the refusal",
        1,
        Duration::from_secs(30),
    );
    child.send(b"/exit\n");
    child.finish();
    mock.join();
    assert!(
        mock.bodies.lock().unwrap().is_empty(),
        "the model was never asked"
    );
}
