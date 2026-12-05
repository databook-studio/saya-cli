//! The saved-rules sub-view: the listing states each rule with when and where
//! it was saved, removal takes out exactly the stated prefix, and the five-fact
//! view is left as it was.

use std::path::{Path, PathBuf};

use saya_agent::{ApprovalPolicy, SessionGrants};
use saya_config::{SavedRule, SavedRulesStore};

use super::answer_with_saved;
use crate::interactive::session::state::SessionState;
use crate::slash::{PermissionsRequest, SavedRulesRequest};

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("tmp-opsaved-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn rule(prefix: &str, session: &str) -> SavedRule {
    SavedRule {
        prefix: prefix.to_owned(),
        saved_at: "2026-12-04T10:00:00Z".to_owned(),
        session: session.to_owned(),
    }
}

fn run(request: PermissionsRequest, saved: Option<&SavedRulesStore>) -> String {
    let mut state = SessionState::new("test", None, "model");
    answer_with_saved(
        &mut state,
        request,
        ApprovalPolicy::Ask,
        &SessionGrants::default(),
        &[],
        saved,
    )
}

#[test]
fn the_listing_states_each_rule_with_when_and_where_it_was_saved() {
    let dir = scratch("list");
    let store = SavedRulesStore::for_project(&dir, &dir);
    store.save(rule("cargo test", "s-one")).expect("save");
    store.save(rule("git status", "s-two")).expect("save");
    let text = run(
        PermissionsRequest::saved(SavedRulesRequest::List),
        Some(&store),
    );
    assert!(text.contains("Saved rules for this project (2)"), "{text}");
    assert!(text.contains("cargo test"), "{text}");
    assert!(text.contains("2026-12-04T10:00:00Z"), "{text}");
    assert!(text.contains("s-one") && text.contains("s-two"), "{text}");
    assert!(
        text.contains("/permissions forget"),
        "names the removal: {text}"
    );
}

#[test]
fn an_empty_store_says_how_a_rule_is_saved() {
    let dir = scratch("empty");
    let store = SavedRulesStore::for_project(&dir, &dir);
    let text = run(
        PermissionsRequest::saved(SavedRulesRequest::List),
        Some(&store),
    );
    assert!(text.contains("No saved rules"), "{text}");
}

#[test]
fn forget_removes_exactly_the_stated_prefix() {
    let dir = scratch("forget");
    let store = SavedRulesStore::for_project(&dir, &dir);
    store.save(rule("cargo test", "s")).expect("save");
    store.save(rule("git status", "s")).expect("save");
    let text = run(
        PermissionsRequest::saved(SavedRulesRequest::Forget("cargo test".to_owned())),
        Some(&store),
    );
    assert!(text.contains("Forgot saved rule `cargo test`"), "{text}");
    assert!(
        text.contains("New sessions"),
        "says when it takes effect: {text}"
    );
    let left: Vec<String> = store.load().rules.into_iter().map(|r| r.prefix).collect();
    assert_eq!(left, vec!["git status".to_owned()]);

    let missing = run(
        PermissionsRequest::saved(SavedRulesRequest::Forget("cargo".to_owned())),
        Some(&store),
    );
    assert!(missing.contains("No saved rule `cargo`"), "{missing}");
    assert_eq!(store.load().rules.len(), 1);
}

#[test]
fn a_launch_with_no_store_says_so_and_changes_nothing() {
    let text = run(PermissionsRequest::saved(SavedRulesRequest::List), None);
    assert!(text.contains("unavailable"), "{text}");
}

#[test]
fn the_five_fact_view_is_unchanged() {
    let dir = scratch("five");
    let store = SavedRulesStore::for_project(&dir, &dir);
    store.save(rule("cargo test", "s")).expect("save");
    let text = run(PermissionsRequest::permissions(), Some(&store));
    assert!(text.starts_with("Mode: ask"), "{text}");
    assert!(!text.contains("cargo test"), "{text}");
}
