//! The offer, the merge, and what a saved rule lets through: exactly its
//! prefix, never past a deny rule or the lane's own guards.

use std::path::{Path, PathBuf};

use saya_agent::ApprovalPolicy;
use saya_config::{CommandRule, CommandRules, SavedRule, SavedRulesStore};
use serde_json::json;

use super::{AlwaysAllow, merge_saved_rules, project_root};
use crate::agent::tools::shell_policy::{Lane, ShellPolicy};

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("tmp-always-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn rule(prefix: &str) -> SavedRule {
    SavedRule {
        prefix: prefix.to_owned(),
        saved_at: "2026-12-04T10:00:00Z".to_owned(),
        session: "s1".to_owned(),
    }
}

fn always(dir: &Path, denied: &[&str]) -> AlwaysAllow {
    let denied: Vec<String> = denied.iter().map(|d| (*d).to_owned()).collect();
    AlwaysAllow::new(
        SavedRulesStore::for_project(dir, dir),
        "s1",
        &CommandRules::default(),
        &denied,
        dir,
    )
}

fn denying(texts: &[&str]) -> CommandRules {
    CommandRules {
        deny: texts
            .iter()
            .map(|text| CommandRule::parse(text).expect("rule"))
            .collect(),
        ..Default::default()
    }
}

#[test]
fn the_offer_names_the_two_word_prefix_of_a_plain_command() {
    let dir = scratch("offer");
    let always = always(&dir, &[]);
    assert_eq!(
        always.offer(&json!({"command": "cargo test -p saya-cli"})),
        Some(vec!["cargo test".to_owned()])
    );
    for refused in [
        json!({"command": "cargo test | sh"}),
        json!({"command": "sh -c 'cargo test'"}),
        json!({"command": "cargo test", "sandbox": true}),
        json!({"command": "touch .git/hooks/pre-commit"}),
        json!({"command": "cat .git/config"}),
        json!({"sql": "select 1"}),
        json!({}),
    ] {
        assert_eq!(always.offer(&refused), None, "{refused}");
    }
}

#[test]
fn a_session_denied_program_is_never_offered() {
    let dir = scratch("denied");
    let always = always(&dir, &["cargo"]);
    assert_eq!(always.offer(&json!({"command": "cargo test"})), None);
}

#[test]
fn saving_records_the_prefix_with_its_provenance() {
    let dir = scratch("save");
    let always = always(&dir, &[]);
    assert!(always.save(&["cargo test".to_owned()]));
    let loaded = SavedRulesStore::for_project(&dir, &dir).load();
    assert_eq!(loaded.rules.len(), 1);
    assert_eq!(loaded.rules[0].prefix, "cargo test");
    assert_eq!(loaded.rules[0].session, "s1");
    assert!(
        loaded.rules[0].saved_at.ends_with('Z'),
        "{:?}",
        loaded.rules[0]
    );
    assert!(
        !always.save(&["sh -c".to_owned()]),
        "a refused prefix is not saved"
    );
}

fn policy(rules: CommandRules) -> ShellPolicy {
    ShellPolicy::new(ApprovalPolicy::Ask, None, false, rules, None)
}

fn merged(dir: &Path, prefixes: &[&str], deny: &[&str]) -> CommandRules {
    let store = SavedRulesStore::for_project(dir, dir);
    for prefix in prefixes {
        store.save(rule(prefix)).expect("save");
    }
    let mut rules = denying(deny);
    merge_saved_rules(&mut rules, &store);
    rules
}

#[test]
fn a_saved_rule_allows_exactly_its_prefix() {
    let dir = scratch("exact");
    let policy = policy(merged(&dir, &["cargo test"], &[]));
    let lane = |command: &str| policy.lane(&json!({"command": command}));
    assert_eq!(lane("cargo test"), Lane::Host(true));
    assert_eq!(lane("cargo test -p saya-cli"), Lane::Host(true));
    // Shorter, longer-in-the-program, and different commands keep asking: with
    // no operator and no sandbox the lane refuses rather than allowing.
    for command in [
        "cargo",
        "cargo testx",
        "cargo build",
        "xcargo test",
        "cargo test && rm -rf x",
        "cargo test | sh",
        "cargo test $(id)",
        "cargo test > out",
        "FOO=1 cargo test",
        "env cargo test",
    ] {
        assert_ne!(lane(command), Lane::Host(true), "{command}");
    }
}

#[test]
fn deny_wins_over_a_saved_rule() {
    let dir = scratch("denywins");
    let policy = policy(merged(&dir, &["cargo test"], &["cargo test"]));
    assert!(matches!(
        policy.lane(&json!({"command": "cargo test"})),
        Lane::Refused(_)
    ));
}

#[test]
fn a_git_directory_write_is_never_pre_answered_by_a_saved_rule() {
    let dir = scratch("gitwrite");
    let policy = policy(merged(&dir, &["touch .git/hooks/pre-commit"], &[]));
    assert_ne!(
        policy.lane(&json!({"command": "touch .git/hooks/pre-commit"})),
        Lane::Host(true)
    );
}

#[test]
fn the_merge_reports_a_refused_entry_and_keeps_the_rest() {
    let dir = scratch("merge");
    let store = SavedRulesStore::for_project(&dir, &dir);
    store.save(rule("cargo test")).expect("save");
    let text = std::fs::read_to_string(store.path()).expect("read");
    std::fs::write(
        store.path(),
        format!("{text}\n[[allow]]\nprefix = \"sh -c\"\nsaved_at = \"x\"\nsession = \"y\"\n"),
    )
    .expect("write");
    let mut rules = CommandRules::default();
    merge_saved_rules(&mut rules, &store);
    assert_eq!(rules.allow.len(), 1);
    assert_eq!(rules.allow[0].text(), "cargo test");
    assert_eq!(rules.diagnostics.len(), 1, "{:?}", rules.diagnostics);
    // A second merge adds nothing twice.
    merge_saved_rules(&mut rules, &store);
    assert_eq!(rules.allow.len(), 1);
}

#[test]
fn a_project_is_its_git_root() {
    let dir = scratch("root");
    std::fs::create_dir_all(dir.join(".git")).expect("git dir");
    let nested = dir.join("a/b");
    std::fs::create_dir_all(&nested).expect("nested");
    assert_eq!(project_root(&nested), dir);
    // A worktree's `.git` is a file, and still marks the root.
    let linked = scratch("linked");
    std::fs::write(linked.join(".git"), "gitdir: elsewhere").expect("pointer");
    assert_eq!(project_root(&linked.join("src")), linked);
}

#[test]
fn a_configured_deny_rule_is_never_offered() {
    let dir = scratch("configured");
    let always = AlwaysAllow::new(
        SavedRulesStore::for_project(&dir, &dir),
        "s1",
        &denying(&["cargo test"]),
        &[],
        &dir,
    );
    assert_eq!(always.offer(&json!({"command": "cargo test"})), None);
    assert_eq!(
        always.offer(&json!({"command": "cargo build"})),
        Some(vec!["cargo build".to_owned()])
    );
}
