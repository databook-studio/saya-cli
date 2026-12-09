//! The configured check runs under the shell's own policy: whatever the mode
//! or a deny rule would refuse for the same command, the check is refused too,
//! and a refused check never spawns.

use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{ApprovalPolicy, CancellationToken};
use saya_config::{CommandRule, CommandRules};
use saya_harness::coding::check::CheckSpec;
use saya_harness::runner::HostPolicy;
use serde_json::Value;

use super::{Background, ShellTool, compose_host_only, prompt};
use crate::agent::tools::consent::{Caller, Operator};

struct Answering(bool, AtomicUsize);

#[async_trait]
impl Operator for Answering {
    async fn ask(&self, _: &str, _: &Value) -> bool {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0
    }
}

struct Root(PathBuf);
impl Root {
    fn new(tag: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("saya-check-policy-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(std::fs::canonicalize(path).unwrap())
    }
    fn marker(&self) -> PathBuf {
        self.0.join("ran")
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn deny(text: &str) -> CommandRules {
    CommandRules {
        deny: vec![CommandRule::parse(text).unwrap()],
        ..Default::default()
    }
}

fn tool(
    root: &Path,
    mode: ApprovalPolicy,
    operator: Option<Arc<Answering>>,
    rules: CommandRules,
) -> ShellTool {
    let prompt = operator.map(|op| prompt(op, Caller::Session));
    compose_host_only(
        root,
        mode,
        prompt,
        HostPolicy::default(),
        CancellationToken::new(),
        Background::Off,
        None,
        rules,
    )
    .unwrap()
}

fn touch() -> CheckSpec {
    let args = vec!["-c".to_owned(), "echo out; touch ran".to_owned()];
    CheckSpec::new("sh", args, Duration::from_secs(20), 4096).unwrap()
}

#[tokio::test]
async fn bypass_runs_the_check_on_the_host() {
    let root = Root::new("bypass");
    let run = tool(
        &root.0,
        ApprovalPolicy::Bypass,
        None,
        CommandRules::default(),
    )
    .run_check(&touch())
    .await
    .expect("bypass admits it");
    assert_eq!(run.exit_code, Some(0));
    assert!(run.output.contains("out") && root.marker().exists());
}

#[tokio::test]
async fn read_only_and_never_refuse_the_check() {
    for mode in [ApprovalPolicy::ReadOnly, ApprovalPolicy::Never] {
        let root = Root::new("refused");
        let run = tool(&root.0, mode, None, CommandRules::default())
            .run_check(&touch())
            .await;
        assert!(run.is_none(), "{mode:?}");
        assert!(!root.marker().exists(), "{mode:?} must not spawn");
    }
}

#[tokio::test]
async fn ask_with_nobody_to_ask_refuses_the_check() {
    let root = Root::new("headless");
    let run = tool(&root.0, ApprovalPolicy::Ask, None, CommandRules::default())
        .run_check(&touch())
        .await;
    assert!(run.is_none() && !root.marker().exists());
}

#[tokio::test]
async fn ask_puts_the_check_to_the_operator_and_honours_the_answer() {
    for (answer, runs) in [(true, true), (false, false)] {
        let root = Root::new("asked");
        let operator = Arc::new(Answering(answer, AtomicUsize::new(0)));
        let run = tool(
            &root.0,
            ApprovalPolicy::Ask,
            Some(operator.clone()),
            CommandRules::default(),
        )
        .run_check(&touch())
        .await;
        assert_eq!(
            operator.1.load(Ordering::SeqCst),
            1,
            "the operator is asked once"
        );
        assert_eq!(run.is_some(), runs);
        assert_eq!(root.marker().exists(), runs);
    }
}

#[tokio::test]
async fn a_deny_rule_refuses_the_check_even_under_bypass() {
    let root = Root::new("denied");
    let run = tool(&root.0, ApprovalPolicy::Bypass, None, deny("sh"))
        .run_check(&touch())
        .await;
    assert!(run.is_none() && !root.marker().exists());
}
