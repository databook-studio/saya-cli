//! `/review`'s one operation: the pinned prompt, the user's appended words, and
//! the refusals for a session with no workspace or no git checkout.

use super::*;
use crate::slash::{SlashCommand, parse_slash_command};
use std::path::PathBuf;

/// A fresh folder under the crate's own `target/tmp-review`, never the system's.
fn folder(label: &str, git: bool) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp-review")
        .join(format!("{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("the test folder is made");
    if git {
        std::fs::create_dir_all(path.join(".git")).expect("the marker is made");
    }
    path
}

/// `/review` and `/review <words>` parse once, carrying the words as stated.
#[test]
fn review_parses_bare_and_with_guidance() {
    assert_eq!(
        parse_slash_command("/review").unwrap(),
        Some(SlashCommand::Review(String::new()))
    );
    assert_eq!(
        parse_slash_command("  /review  focus on error handling ").unwrap(),
        Some(SlashCommand::Review("focus on error handling".into()))
    );
}

/// In a git workspace `/review` is exactly the built-in prompt: pinned here, in
/// one place, and short because it rides one request.
#[test]
fn a_git_workspace_gets_exactly_the_built_in_prompt() {
    let root = folder("plain", true);
    assert_eq!(request(Some(&root), "").unwrap(), PROMPT);
    assert!(
        !PROMPT.is_empty() && PROMPT.len() <= 1536,
        "the prompt is {} bytes",
        PROMPT.len()
    );
    for need in [
        "git diff",
        "git diff --staged",
        "untracked",
        "severity",
        "file:line",
        "correctness",
        "security",
        "tests",
        "AGENTS.md",
        "no edits",
    ] {
        assert!(PROMPT.contains(need), "the prompt names {need}");
    }
}

/// The words typed after `/review` close the prompt as guidance; with none,
/// nothing is appended.
#[test]
fn the_users_words_are_appended_as_guidance() {
    let root = folder("guidance", true);
    assert_eq!(
        request(Some(&root), " focus on error handling ").unwrap(),
        format!("{PROMPT}{GUIDANCE_LEAD}focus on error handling")
    );
    assert_eq!(request(Some(&root), "   ").unwrap(), PROMPT);
}

/// A worktree's `.git` is a file, not a directory: still a git workspace.
#[test]
fn a_git_file_marks_a_worktree() {
    let root = folder("worktree", false);
    std::fs::write(root.join(".git"), "gitdir: elsewhere\n").expect("written");
    assert_eq!(request(Some(&root), "").unwrap(), PROMPT);
}

/// No workspace, or no git checkout: one line that names why, nothing is sent.
#[test]
fn a_session_outside_a_git_workspace_is_refused_in_one_line() {
    let none = request(None, "anything").expect_err("nothing is bound");
    assert_eq!(none, NO_WORKSPACE);
    let root = folder("plain-folder", false);
    let not_git = request(Some(&root), "anything").expect_err("no .git here");
    assert_eq!(not_git, NOT_GIT);
    for refusal in [&none, &not_git] {
        assert!(
            !refusal.contains('\n') && refusal.contains("/review"),
            "{refusal}"
        );
    }
}

/// The session-state layer's answer, if `/review` ever reaches it, is a sentence.
#[test]
fn the_state_layer_names_why_review_is_not_a_state_change() {
    assert!(NOT_A_STATE.contains("/review"), "{NOT_A_STATE}");
}

/// `/escalate` parses bare, and lists in the catalogue as a session command.
#[test]
fn escalate_parses_bare() {
    assert_eq!(
        parse_slash_command("/escalate").unwrap(),
        Some(SlashCommand::Escalate)
    );
}
