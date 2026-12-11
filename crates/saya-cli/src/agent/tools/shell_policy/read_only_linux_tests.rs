//! `read-only` on Linux: the whole checkout is write-denied, and Landlock
//! expresses that as a read-and-execute-only root, so the sandbox proves and
//! the mode serves its shell there instead of refusing it.

use std::path::Path;

use saya_agent::ApprovalPolicy;
use saya_config::CommandRules;
use serde_json::json;

use super::compose::prove;
use super::policy::{Lane, ShellPolicy};

/// A host that proves the sandbox for an asking mode proves it for `read-only`
/// too; a host without Landlock skips, as every sandbox test does.
#[test]
fn read_only_proves_a_sandbox_wherever_ask_does() {
    let checkout = tempfile::tempdir().expect("a checkout");
    let root = checkout.path().canonicalize().expect("canonical root");
    std::fs::write(root.join("seed.txt"), "seed\n").unwrap();
    if prove(&root, ApprovalPolicy::Ask).is_none() {
        eprintln!("skipping: this host does not prove a sandbox");
        return;
    }
    let spawn = prove(&root, ApprovalPolicy::ReadOnly)
        .expect("a write-denied root is expressible, so read-only proves");
    let script = format!(
        "cat '{root}/seed.txt' && ls '{root}' >/dev/null && ! (echo x > '{root}/new.txt')",
        root = root.display()
    );
    let out = spawn
        .command(Path::new("/bin/sh"))
        .args(["-c", &script])
        .output()
        .expect("the sandboxed shell runs");
    assert!(
        out.status.success(),
        "read and list work, a write is refused: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!root.join("new.txt").exists(), "the checkout is unchanged");
    let policy = ShellPolicy::new(
        ApprovalPolicy::ReadOnly,
        None,
        true,
        CommandRules::default(),
        None,
    );
    assert_eq!(
        policy.lane(&json!({ "command": "ls" })),
        Lane::Sandbox(None),
        "a proven read-only sandbox serves the call, it is not refused"
    );
}
