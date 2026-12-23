//! A shell lives through mode switches: whether its sandboxed command may
//! write is the mode's at that call, never the mode it was composed under.
//! Every case checks the file on disk, not only the lane.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use saya_agent::{ApprovalPolicy, CancellationToken};
use saya_config::CommandRules;
use saya_harness::runner::HostPolicy;
use saya_harness::runner::sandbox::RunnerSpawn;
use serde_json::{Value, json};

use super::confinement::Confinements;
use super::{Background, ModeCell, ShellPlacement, ShellTool, compose_sandboxed, prove};

struct Checkout(PathBuf);

impl Checkout {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "saya-shell-switch-{label}-{}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        let path = path.canonicalize().unwrap();
        std::fs::write(path.join("a.txt"), "original\n").unwrap();
        Self(path)
    }

    fn untouched(&self) -> bool {
        std::fs::read_to_string(self.0.join("a.txt")).unwrap() == "original\n"
            && !self.0.join("new.txt").exists()
    }
}

impl Drop for Checkout {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const WRITE: &str = "echo changed > a.txt; echo made > new.txt";

/// The shell composed under `composed`, following `mode`; `None` where this
/// host proves no sandbox.
fn shell(root: &Path, composed: ApprovalPolicy, mode: &ModeCell) -> Option<ShellTool> {
    let spawn = prove(root, composed)?;
    let tool = compose_sandboxed(
        ShellPlacement::root(root),
        composed,
        spawn,
        None,
        HostPolicy::default(),
        CancellationToken::new(),
        Background::Owned,
        CommandRules::default(),
    );
    Some(tool.following_mode(mode.clone()))
}

fn sandboxed(command: &str) -> Value {
    json!({"command": command, "sandbox": true})
}

#[tokio::test]
async fn a_switch_to_read_only_leaves_the_checkout_as_it_was_by_every_way_in() {
    let checkout = Checkout::new("narrow");
    let mode = ModeCell::new(ApprovalPolicy::Ask);
    let Some(shell) = shell(&checkout.0, ApprovalPolicy::Ask, &mode) else {
        return;
    };
    mode.set(ApprovalPolicy::ReadOnly).unwrap();

    let ran = shell.run_call(&sandboxed(WRITE)).await.unwrap();
    assert_ne!(ran["exit_code"], 0, "{ran}");
    assert!(checkout.untouched(), "a sandbox call wrote: {ran}");

    let ran = shell.run_call(&json!({"command": WRITE})).await.unwrap();
    assert!(checkout.untouched(), "a plain call wrote: {ran}");

    let ran = shell.user_call(WRITE).await.unwrap();
    assert!(checkout.untouched(), "the user's command wrote: {ran}");

    let mut background = sandboxed(WRITE);
    background["run_in_background"] = json!(true);
    let started = shell.run_call(&background).await.unwrap();
    let id = started["id"].clone();
    let mut read = shell
        .call("shell_output", &json!({"id": id}))
        .await
        .unwrap();
    if read["status"] == "running" {
        read = shell
            .call("shell_output", &json!({"id": id}))
            .await
            .unwrap();
    }
    assert_ne!(read["status"], "running", "{read}");
    assert!(checkout.untouched(), "a background run wrote: {read}");

    mode.set(ApprovalPolicy::Ask).unwrap();
    let ran = shell.run_call(&sandboxed(WRITE)).await.unwrap();
    assert_eq!(ran["exit_code"], 0, "leaving read-only writes again: {ran}");
    assert!(!checkout.untouched());
}

#[tokio::test]
async fn a_shell_composed_read_only_writes_and_reaches_the_host_after_a_switch() {
    let checkout = Checkout::new("widen");
    let mode = ModeCell::new(ApprovalPolicy::ReadOnly);
    let Some(shell) = shell(&checkout.0, ApprovalPolicy::ReadOnly, &mode) else {
        return;
    };
    shell.run_call(&sandboxed(WRITE)).await.unwrap();
    assert!(checkout.untouched());

    mode.set(ApprovalPolicy::Ask).unwrap();
    let ran = shell.run_call(&sandboxed(WRITE)).await.unwrap();
    assert_eq!(ran["exit_code"], 0, "{ran}");
    assert!(!checkout.untouched());

    mode.set(ApprovalPolicy::Bypass).unwrap();
    let ran = shell.run_call(&json!({"command": "true"})).await.unwrap();
    assert_eq!(ran["sandboxed"], false, "the host lane is there: {ran}");
}

#[tokio::test]
async fn never_runs_nothing_in_the_sandbox_either() {
    let checkout = Checkout::new("never");
    let mode = ModeCell::new(ApprovalPolicy::Ask);
    let Some(shell) = shell(&checkout.0, ApprovalPolicy::Ask, &mode) else {
        return;
    };
    mode.set(ApprovalPolicy::Never).unwrap();
    let refused = shell.run_call(&sandboxed(WRITE)).await;
    assert!(refused.is_err(), "{refused:?}");
    assert!(checkout.untouched());
}

#[tokio::test]
async fn with_no_write_denied_sandbox_the_call_is_refused_not_run_writable() {
    fn only_writable(root: &Path, policy: ApprovalPolicy) -> Option<RunnerSpawn> {
        (policy != ApprovalPolicy::ReadOnly)
            .then(|| prove(root, policy))
            .flatten()
    }
    let checkout = Checkout::new("unproven");
    let mode = ModeCell::new(ApprovalPolicy::Ask);
    let Some(shell) = shell(&checkout.0, ApprovalPolicy::Ask, &mode) else {
        return;
    };
    let spawn = prove(&checkout.0, ApprovalPolicy::Ask).unwrap();
    let shell = shell.with_confinements(
        Confinements::new(&checkout.0, ApprovalPolicy::Ask, spawn).with_prover(only_writable),
    );
    mode.set(ApprovalPolicy::ReadOnly).unwrap();

    let refused = shell
        .run_call(&sandboxed(WRITE))
        .await
        .expect_err("nothing runs");
    assert!(refused.to_string().contains("read-only"), "{refused}");
    assert!(checkout.untouched());
}
