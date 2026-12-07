//! `/init`'s one operation: the built-in prompt, its existing-file branch, the
//! user's appended words, and the refusal for a session with no workspace.

use super::*;
use crate::slash::{SlashCommand, parse_slash_command};
use std::path::PathBuf;

/// A fresh folder under the crate's own `target/tmp-init`, never the system's.
fn folder(label: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp-init")
        .join(format!("{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("the test folder is made");
    path
}

/// `/init` and `/init <words>` parse once, carrying the words as stated.
#[test]
fn init_parses_bare_and_with_guidance() {
    assert_eq!(
        parse_slash_command("/init").unwrap(),
        Some(SlashCommand::Init(String::new()))
    );
    assert_eq!(
        parse_slash_command("  /init   focus on tests ").unwrap(),
        Some(SlashCommand::Init("focus on tests".into()))
    );
}

/// With no `AGENTS.md`, `/init` is exactly the built-in prompt, and the prompt
/// stays short: it rides one request, and only the one the user asked for.
#[test]
fn a_fresh_workspace_gets_exactly_the_built_in_prompt() {
    let root = folder("fresh");
    let prompt = request(Some(&root), "").expect("a workspace is bound");
    assert_eq!(prompt, PROMPT_NEW);
    assert!(
        !PROMPT_NEW.is_empty() && PROMPT_NEW.len() < 1536,
        "the prompt is {} bytes: short, and not empty",
        PROMPT_NEW.len()
    );
    for need in ["AGENTS.md", "workspace root", "manifests", "commands"] {
        assert!(PROMPT_NEW.contains(need), "the prompt names {need}");
    }
}

/// An existing `AGENTS.md` changes the instruction: improve it in place, never
/// replace it wholesale. The new-file wording is not sent in that case.
#[test]
fn an_existing_file_is_improved_not_replaced() {
    let root = folder("existing");
    std::fs::write(root.join("AGENTS.md"), "# notes\n").expect("the file is written");
    let prompt = request(Some(&root), "").expect("a workspace is bound");
    assert_eq!(prompt, PROMPT_EXISTING);
    assert!(
        PROMPT_EXISTING.len() < 1536,
        "{} bytes",
        PROMPT_EXISTING.len()
    );
    for need in [
        "already exists",
        "propose improvements",
        "edit it",
        "wholesale",
    ] {
        assert!(PROMPT_EXISTING.contains(need), "the prompt says {need}");
    }
    assert_ne!(PROMPT_EXISTING, PROMPT_NEW);
}

/// The words typed after `/init` close the prompt as additional guidance, on
/// both branches; without words nothing is appended.
#[test]
fn the_users_words_are_appended_as_guidance() {
    let root = folder("guidance");
    let fresh = request(Some(&root), "focus on tests").expect("bound");
    assert_eq!(fresh, format!("{PROMPT_NEW}{GUIDANCE_LEAD}focus on tests"));
    std::fs::write(root.join("AGENTS.md"), "x").expect("written");
    let existing = request(Some(&root), "focus on tests").expect("bound");
    assert_eq!(
        existing,
        format!("{PROMPT_EXISTING}{GUIDANCE_LEAD}focus on tests")
    );
    assert!(GUIDANCE_LEAD.contains("guidance"), "{GUIDANCE_LEAD:?}");
}

/// No workspace bound: one line that names why, and nothing is sent.
#[test]
fn no_workspace_is_refused_in_one_line() {
    let refusal = request(None, "anything").expect_err("nothing is bound");
    assert_eq!(refusal, NO_WORKSPACE);
    assert!(
        !refusal.contains('\n') && refusal.contains("workspace"),
        "{refusal}"
    );
}

/// A directory named `AGENTS.md` is not the file: the new-file prompt applies.
#[test]
fn a_directory_called_agents_md_is_not_an_existing_file() {
    let root = folder("dir");
    std::fs::create_dir_all(root.join("AGENTS.md")).expect("the directory is made");
    assert_eq!(request(Some(&root), "").unwrap(), PROMPT_NEW);
}

/// The session-state layer's answer, if `/init` ever reaches it, is a sentence.
#[test]
fn the_state_layer_names_why_init_is_not_a_state_change() {
    assert!(NOT_A_STATE.contains("/init"), "{NOT_A_STATE}");
}
