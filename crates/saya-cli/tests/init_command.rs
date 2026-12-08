//! `/init` through the real binary over a scripted provider: one operation, an
//! ordinary model turn. The built-in prompt rides the request the user asked
//! for and no other, and a folder with no workspace sends nothing at all.
#![cfg(unix)]

#[path = "headless_session/provider.rs"]
mod provider;
#[path = "oneshot_ndjson/support.rs"]
mod support;

use provider::answering;
use std::path::Path;
use support::{repository, saya, temp_root, text};

/// A phrase only the built-in prompt carries.
const MARKER: &str = "AGENTS.md at the workspace root";

/// One `--turn-file` turn of `line`, and the request bodies the model saw.
fn turn(root: &Path, repo: &Path, line: &str) -> (std::process::Output, Vec<String>) {
    let file = root.join("turn.txt");
    std::fs::write(&file, line).unwrap();
    let provider = answering(vec!["done"]);
    let output = saya(
        root,
        repo,
        &provider.address,
        &["--turn-file", file.to_str().unwrap()],
    );
    let bodies = provider.bodies.lock().unwrap().clone();
    (output, bodies)
}

/// `/init focus on tests` is a turn whose message is the built-in prompt with
/// the words appended; the typed command is not what the model reads.
#[test]
fn init_sends_the_built_in_prompt_with_the_users_words() {
    let root = temp_root("init-turn");
    let repo = repository(&root);
    let (output, bodies) = turn(&root, &repo, "/init focus on tests");
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "the turn runs: {stdout} {stderr}");
    let body = bodies.first().expect("the model was asked");
    assert!(
        body.contains(MARKER),
        "the built-in prompt is the message: {body}"
    );
    assert!(
        body.contains("focus on tests"),
        "the words are appended: {body}"
    );
    assert!(
        !body.contains("/init focus"),
        "the typed command is not sent: {body}"
    );
    assert!(
        !body.contains("propose improvements"),
        "a fresh folder gets the new-file wording: {body}"
    );
}

/// An `AGENTS.md` already in the workspace switches the wording to improving it.
#[test]
fn init_over_an_existing_agents_file_says_to_improve_it() {
    let root = temp_root("init-existing");
    let repo = repository(&root);
    std::fs::write(repo.join("AGENTS.md"), "# notes\n").unwrap();
    let (output, bodies) = turn(&root, &repo, "/init");
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "the turn runs: {stdout} {stderr}");
    let body = bodies.first().expect("the model was asked");
    assert!(body.contains(MARKER), "{body}");
    assert!(
        body.contains("propose improvements"),
        "the existing-file branch: {body}"
    );
}

/// A normal turn never carries the prompt: it is sent only when typed.
#[test]
fn a_normal_turn_does_not_carry_the_init_prompt() {
    let root = temp_root("init-absent");
    let repo = repository(&root);
    let (output, bodies) = turn(&root, &repo, "what is in this folder");
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "the turn runs: {stdout} {stderr}");
    let body = bodies.first().expect("the model was asked");
    assert!(
        !body.contains(MARKER),
        "nothing rides other requests: {body}"
    );
}

/// No workspace: one line naming why, the turn errors, the model is never asked.
#[test]
fn init_without_a_workspace_is_refused_and_asks_nothing() {
    let root = temp_root("init-none");
    let _repo = repository(&root);
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let (output, bodies) = turn(&root, &home, "/init");
    let (stdout, stderr) = text(&output);
    assert!(
        !output.status.success(),
        "the refusal ends the turn errored: {stdout} {stderr}"
    );
    assert!(
        format!("{stdout}{stderr}").contains("workspace"),
        "the refusal names why: {stdout} {stderr}"
    );
    assert!(bodies.is_empty(), "the model was never asked: {bodies:?}");
}
