//! A call asked about although it usually runs unasked says why. What is asked
//! is exactly what was asked before.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use saya_agent::ApprovalPolicy;
use saya_config::CommandRules;
use serde_json::{Value, json};

use super::policy::ShellPolicy;
use crate::agent::tools::consent::{Caller, Operator, SerialisedOperator};
use crate::chat::Checkout;

/// Refuses, and keeps each question's reason.
#[derive(Default)]
struct Reasons(Mutex<Vec<Option<&'static str>>>);

#[async_trait]
impl Operator for Reasons {
    async fn ask(&self, _subject: &str, _arguments: &Value) -> bool {
        self.0.lock().unwrap().push(None);
        false
    }

    async fn ask_because(
        &self,
        _subject: &str,
        _arguments: &Value,
        _checkout: Option<&Checkout>,
        why: &'static str,
    ) -> bool {
        self.0.lock().unwrap().push(Some(why));
        false
    }
}

/// The reason given when `command` is asked about in a checkout holding
/// `config`, or `None` when it was not asked at all.
async fn asked(config: &str, command: &str) -> Option<Option<&'static str>> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "saya-why-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(root.join(".git/objects")).unwrap();
    std::fs::create_dir_all(root.join(".git/refs")).unwrap();
    std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(root.join(".git/config"), config).unwrap();
    let operator = Arc::new(Reasons::default());
    // Through the gate every job wraps its operator in.
    let gate = Arc::new(SerialisedOperator::new(
        Arc::clone(&operator) as Arc<dyn Operator>,
        Default::default(),
    ));
    let policy = ShellPolicy::new(
        ApprovalPolicy::Ask,
        Some(super::prompt(gate, Caller::Session)),
        false,
        CommandRules::default(),
        Some(root.clone()),
    );
    policy.approve(&json!({"command": command})).await;
    let _ = std::fs::remove_dir_all(&root);
    let reasons = std::mem::take(&mut *operator.0.lock().unwrap());
    reasons.first().copied()
}

const PLAIN: &str = "[core]\n\trepositoryformatversion = 0\n";
#[cfg(unix)]
const PROGRAMS: &str = "[core]\n\trepositoryformatversion = 0\n\tfsmonitor = ./run-me\n";

#[cfg(unix)]
#[tokio::test]
async fn a_repository_that_runs_programs_is_named() {
    assert_eq!(asked(PLAIN, "git status").await, None, "asked nothing");
    let why = asked(PROGRAMS, "git status").await.flatten();
    assert!(
        why.is_some_and(|why| why.contains("Git settings")),
        "{why:?}"
    );
}

#[tokio::test]
async fn a_git_folder_write_and_a_redirect_are_named() {
    let why = asked(PLAIN, "cat a > .git/config").await.flatten();
    assert!(why.is_some_and(|why| why.contains("Git folder")), "{why:?}");
    let why = asked(PLAIN, "cat a > b").await.flatten();
    assert!(why.is_some_and(|why| why.contains("redirects")), "{why:?}");
}

#[tokio::test]
async fn a_command_asked_for_what_it_is_says_nothing_more() {
    assert_eq!(asked(PLAIN, "cargo test").await, Some(None));
}
