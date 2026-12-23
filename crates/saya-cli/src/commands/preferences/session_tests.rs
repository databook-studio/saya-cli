//! The preference verbs through the session seam every surface uses: the bound
//! root is the only project seen, and the file is what they change.

use super::session::run_in_session;
use crate::cli::PreferencesCommand;
use saya_store::SqliteStateStore;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

fn unique_dir(label: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "saya-preferences-session-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(&dir).unwrap()
}

fn fresh_store(label: &str) -> SqliteStateStore {
    SqliteStateStore::new(unique_dir(label).join("state.sqlite3"))
}

fn add(text: &str, everywhere: bool) -> PreferencesCommand {
    PreferencesCommand::Add {
        text: text.into(),
        everywhere,
    }
}

fn list() -> PreferencesCommand {
    PreferencesCommand::List { everywhere: false }
}

/// The first `pp-…` token in a listing — 35 chars, `pp-` plus 32 hex.
fn preference_id(text: &str) -> String {
    text.split_whitespace()
        .map(|token| token.trim_end_matches('.'))
        .find(|token| token.len() == 35 && token.starts_with("pp-"))
        .expect("a pp- id in the listing")
        .to_owned()
}

/// With no bound root nothing is written under the launch directory; only
/// the everywhere section is reachable.
#[tokio::test]
async fn no_bound_root_reaches_only_everywhere() {
    let store = fresh_store("no-root");
    for command in [list(), add("x", false), PreferencesCommand::ForgetAll] {
        let (code, message) = run_in_session(command, None, &store).await;
        assert_eq!(code, 2, "{message}");
        assert!(message.contains("no project worktree here"), "{message}");
    }
    let (code, added) = run_in_session(add("use British spelling", true), None, &store).await;
    assert_eq!(code, 0, "{added}");
    let everywhere = PreferencesCommand::List { everywhere: true };
    let (code, listing) = run_in_session(everywhere, None, &store).await;
    assert_eq!(code, 0, "{listing}");
    assert!(listing.contains("use British spelling"), "{listing}");
}

#[tokio::test]
async fn add_list_edit_forget_go_through_the_file() {
    let root = unique_dir("round-trip");
    let store = fresh_store("round-trip");
    let (code, added) = run_in_session(add("prefer tabs", false), Some(&root), &store).await;
    assert_eq!(code, 0, "{added}");
    assert!(added.contains("Added preference pp-"), "{added}");

    let (code, listing) = run_in_session(list(), Some(&root), &store).await;
    assert_eq!(code, 0, "{listing}");
    let file = store.database_path().with_file_name("MEMORY.md");
    assert!(
        listing.contains(&format!("File: {}", file.display())),
        "{listing}"
    );
    assert!(
        listing.contains("They never grant permissions"),
        "{listing}"
    );
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("- prefer tabs")
    );

    let edit = PreferencesCommand::Edit {
        id: preference_id(&listing),
        text: "prefer spaces".into(),
    };
    let (code, edited) = run_in_session(edit, Some(&root), &store).await;
    assert_eq!(code, 0, "{edited}");
    let id = preference_id(&edited);

    let forget = PreferencesCommand::Forget { id: id.clone() };
    let (code, forgotten) = run_in_session(forget.clone(), Some(&root), &store).await;
    assert_eq!(code, 0, "{forgotten}");
    let (code, again) = run_in_session(forget, Some(&root), &store).await;
    assert_eq!(code, 2, "{again}");
    let (_, empty) = run_in_session(list(), Some(&root), &store).await;
    assert!(empty.contains("Nothing remembered for"), "{empty}");
}

/// Another project's choices are neither listed nor reachable by id, and
/// forget-all leaves the everywhere section.
#[tokio::test]
async fn another_root_sees_only_everywhere() {
    let (root_a, root_b) = (unique_dir("iso-a"), unique_dir("iso-b"));
    let store = fresh_store("isolation");
    let (_, added) = run_in_session(add("root a only", false), Some(&root_a), &store).await;
    let id = preference_id(&added);
    run_in_session(add("for all", true), Some(&root_a), &store).await;

    let (_, listing) = run_in_session(list(), Some(&root_b), &store).await;
    assert!(listing.contains("for all"), "{listing}");
    assert!(!listing.contains("root a only"), "{listing}");
    let forget = PreferencesCommand::Forget { id };
    let (code, refused) = run_in_session(forget, Some(&root_b), &store).await;
    assert_eq!(code, 2, "{refused}");

    let (_, cleared) = run_in_session(PreferencesCommand::ForgetAll, Some(&root_a), &store).await;
    assert!(cleared.contains("Forgot 1 preferences"), "{cleared}");
    let (_, listing) = run_in_session(list(), Some(&root_a), &store).await;
    assert!(listing.contains("for all"), "{listing}");
}

#[tokio::test]
async fn refused_text_and_ids_say_why_and_a_broken_file_is_left_alone() {
    let root = unique_dir("refusals");
    let store = fresh_store("refusals");
    let (code, message) = run_in_session(add("api_key=abc123", false), Some(&root), &store).await;
    assert_eq!(code, 2);
    assert!(message.contains("not accepted"), "{message}");
    let forget = PreferencesCommand::Forget { id: "nope".into() };
    let (code, message) = run_in_session(forget, Some(&root), &store).await;
    assert_eq!(code, 2);
    assert!(message.contains("not a preference id"), "{message}");

    let file = store.database_path().with_file_name("MEMORY.md");
    std::fs::write(&file, [0xff_u8]).unwrap();
    let (code, message) = run_in_session(add("x y z", false), Some(&root), &store).await;
    assert_eq!(code, 2, "{message}");
    assert!(message.contains("MEMORY.md"), "{message}");
    assert_eq!(std::fs::read(&file).unwrap(), [0xff_u8]);
}
