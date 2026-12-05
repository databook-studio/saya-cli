//! The loosened offer at the adapter: several prefixes for a compound command,
//! the rules that already cover a segment, saving each prefix, and what the
//! saved rules pre-answer through the shell policy.

use std::path::{Path, PathBuf};

use saya_agent::ApprovalPolicy;
use saya_config::{CommandRule, CommandRules, SavedRule, SavedRulesStore};
use serde_json::json;

use super::{AlwaysAllow, merge_saved_rules};
use crate::agent::tools::shell_policy::{Lane, ShellPolicy};

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("tmp-offer-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn always(dir: &Path, allowed: &[&str]) -> AlwaysAllow {
    let rules = CommandRules {
        allow: allowed
            .iter()
            .map(|rule| CommandRule::parse(rule).expect("rule"))
            .collect(),
        ..Default::default()
    };
    AlwaysAllow::new(
        SavedRulesStore::for_project(dir, dir),
        "s1",
        &rules,
        &[],
        dir,
    )
}

fn strings(items: &[&str]) -> Option<Vec<String>> {
    Some(items.iter().map(|item| (*item).to_owned()).collect())
}

#[test]
fn a_compound_command_is_offered_every_prefix_it_needs() {
    let dir = scratch("compound");
    let always = always(&dir, &[]);
    for (command, expected) in [
        (
            "cargo build && cargo test",
            strings(&["cargo build", "cargo test"]),
        ),
        ("cargo test 2>&1 | tail -20", strings(&["cargo test"])),
        ("make", strings(&["make"])),
        ("ls -la", strings(&["ls"])),
        ("python3 -m pytest -x", strings(&["python3 -m pytest"])),
        ("cargo test > out.txt", None),
        ("cargo test && rm x", None),
        ("python x.py", None),
        ("find . -delete", None),
    ] {
        assert_eq!(
            always.offer(&json!({ "command": command })),
            expected,
            "{command}"
        );
    }
}

#[test]
fn a_segment_an_existing_rule_allows_needs_no_new_prefix() {
    let dir = scratch("existing");
    let always = always(&dir, &["cargo build"]);
    assert_eq!(
        always.offer(&json!({"command": "cargo build && cargo test"})),
        strings(&["cargo test"])
    );
    assert_eq!(always.offer(&json!({"command": "cargo build"})), None);
}

#[test]
fn saving_stores_each_offered_prefix() {
    let dir = scratch("save-all");
    let always = always(&dir, &[]);
    assert!(always.save(&["cargo build".to_owned(), "cargo test".to_owned()]));
    let loaded = SavedRulesStore::for_project(&dir, &dir).load();
    let prefixes: Vec<_> = loaded
        .rules
        .iter()
        .map(|rule| rule.prefix.as_str())
        .collect();
    assert_eq!(prefixes, ["cargo build", "cargo test"]);
}

#[test]
fn saved_rules_pre_answer_plumbing_and_still_ask_past_it() {
    let dir = scratch("policy");
    let store = SavedRulesStore::for_project(&dir, &dir);
    for prefix in ["cargo test", "find"] {
        store
            .save(SavedRule {
                prefix: prefix.to_owned(),
                saved_at: "2026-12-04T10:00:00Z".to_owned(),
                session: "s1".to_owned(),
            })
            .expect("save");
    }
    let mut rules = CommandRules::default();
    merge_saved_rules(&mut rules, &store);
    let policy = ShellPolicy::new(ApprovalPolicy::Ask, None, false, rules, None);
    let lane = |command: &str| policy.lane(&json!({ "command": command }));
    for command in [
        "cargo test 2>&1 | tail -20",
        "cargo test | grep ok | wc -l",
        "find . -name x",
    ] {
        assert_eq!(lane(command), Lane::Host(true), "{command}");
    }
    for command in [
        "cargo test > out.txt",
        "cargo test | tee x",
        "cargo test && rm -rf x",
        "cargo test $(evil)",
        "find . -delete",
    ] {
        assert_ne!(lane(command), Lane::Host(true), "{command}");
    }
}
