//! `ask` with someone to answer puts a sandboxed command that can change files
//! to them, unless a rule, a remembered answer or the read-only set covers it.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use saya_agent::{ApprovalPolicy, SessionGrants};
use saya_config::{CommandRule, CommandRules};
use serde_json::{Value, json};

use super::policy::ShellPolicy;
use crate::agent::tools::consent::{Caller, Operator};

/// Refuses, and keeps what it was asked.
#[derive(Default)]
struct Seen {
    grants: SessionGrants,
    asked: Mutex<Vec<Value>>,
    unattended: bool,
}

#[async_trait]
impl Operator for Seen {
    async fn ask(&self, _subject: &str, arguments: &Value) -> bool {
        self.asked.lock().unwrap().push(arguments.clone());
        false
    }

    fn grants(&self) -> Option<SessionGrants> {
        Some(self.grants.clone())
    }

    fn attended(&self) -> bool {
        !self.unattended
    }
}

impl Seen {
    fn holding(token: &str) -> Arc<Self> {
        let seen = Self::default();
        seen.grants.grant(token);
        Arc::new(seen)
    }

    fn asked(&self) -> Vec<Value> {
        self.asked.lock().unwrap().clone()
    }
}

fn rules(allow: &[&str], deny: &[&str]) -> CommandRules {
    let parse = |texts: &[&str]| {
        texts
            .iter()
            .map(|text| CommandRule::parse(text).expect("the test rule parses"))
            .collect()
    };
    CommandRules {
        allow: parse(allow),
        deny: parse(deny),
        ..Default::default()
    }
}

fn shell(
    mode: ApprovalPolicy,
    seen: &Arc<Seen>,
    has_sandbox: bool,
    rules: CommandRules,
) -> ShellPolicy {
    let operator: Arc<dyn Operator> = seen.clone();
    let prompt = crate::agent::tools::shell_policy::prompt(operator, Caller::Session);
    ShellPolicy::new(
        mode,
        Some(prompt),
        has_sandbox,
        rules,
        Some(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))),
    )
}

fn ask_shell(seen: &Arc<Seen>) -> ShellPolicy {
    shell(ApprovalPolicy::Ask, seen, true, CommandRules::default())
}

fn boxed(command: &str) -> Value {
    json!({ "command": command, "sandbox": true })
}

fn host(command: &str) -> Value {
    json!({ "command": command })
}

#[tokio::test]
async fn ask_puts_a_writing_sandboxed_command_to_the_operator() {
    let seen = Arc::new(Seen::default());
    let policy = ask_shell(&seen);
    let call = boxed("touch made");
    assert!(policy.would_ask(&call));
    assert!(!policy.approve(&call).await, "the refusal stands");
    assert_eq!(
        seen.asked(),
        std::slice::from_ref(&call),
        "it still says sandbox"
    );
    assert!(policy.refusal_detail(&call).is_none());
}

#[tokio::test]
async fn other_modes_and_unattended_runs_keep_the_sandbox_unasked() {
    for mode in [
        ApprovalPolicy::AcceptEdits,
        ApprovalPolicy::Bypass,
        ApprovalPolicy::ReadOnly,
    ] {
        let seen = Arc::new(Seen::default());
        let policy = shell(mode, &seen, true, CommandRules::default());
        let call = boxed("touch made");
        assert!(!policy.would_ask(&call), "{mode:?}");
        assert!(policy.approve(&call).await, "{mode:?}");
        assert!(seen.asked().is_empty(), "{mode:?}");
    }
    let seen = Arc::new(Seen {
        unattended: true,
        ..Default::default()
    });
    let policy = ask_shell(&seen);
    assert!(!policy.would_ask(&boxed("touch made")));
    assert!(policy.approve(&boxed("touch made")).await);
    assert!(seen.asked().is_empty());
}

#[tokio::test]
async fn a_rule_the_read_only_set_and_a_remembered_answer_skip_the_question() {
    let seen = Arc::new(Seen::default());
    let allowed = shell(
        ApprovalPolicy::Ask,
        &seen,
        true,
        rules(&["touch made"], &[]),
    );
    assert!(!allowed.would_ask(&boxed("touch made")));
    assert!(!ask_shell(&seen).would_ask(&boxed("ls -la")));
    for token in ["sandbox:touch made", "shell:touch made"] {
        let remembering = Seen::holding(token);
        let policy = ask_shell(&remembering);
        assert!(!policy.would_ask(&boxed("touch made")), "{token}");
        assert!(policy.approve(&boxed("touch made")).await, "{token}");
    }
    assert!(seen.asked().is_empty());
}

#[tokio::test]
async fn a_sandbox_answer_never_admits_the_host() {
    let seen = Seen::holding("sandbox:touch made");
    let policy = ask_shell(&seen);
    assert!(policy.would_ask(&host("touch made")));
    assert!(!policy.approve(&host("touch made")).await);
    // With no sandbox lane the call runs on the host, so it is a host call.
    let policy = shell(ApprovalPolicy::Ask, &seen, false, CommandRules::default());
    assert!(!policy.approve(&boxed("touch made")).await);
    assert_eq!(seen.asked().last(), Some(&host("touch made")));
}

#[tokio::test]
async fn a_deny_rule_refuses_first_and_the_git_directory_always_asks() {
    let seen = Arc::new(Seen::default());
    let denied = shell(ApprovalPolicy::Ask, &seen, true, rules(&[], &["touch"]));
    assert!(!denied.approve(&boxed("touch made")).await);
    assert!(denied.refusal_detail(&boxed("touch made")).is_some());
    assert!(seen.asked().is_empty());
    let allowed = shell(ApprovalPolicy::Ask, &seen, true, rules(&["touch"], &[]));
    assert!(allowed.would_ask(&boxed("touch .git/hooks/pre-commit")));
}
