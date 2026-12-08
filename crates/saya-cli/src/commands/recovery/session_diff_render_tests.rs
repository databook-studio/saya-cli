//! The `/diff` text and its `run_recovery` arms, over a real per-edit store.

use std::fs;

use saya_types::EditSource;

use super::testing::{SESSION, Sandbox, record_commit};
use super::*;
use crate::interactive::session::lifecycle::recovery::RecoveryHandle;

fn handle(sandbox: &Sandbox) -> RecoveryHandle {
    RecoveryHandle::new(&sandbox.outer.join("sessions"), SESSION)
}

fn edit(sandbox: &Sandbox, path: &str, before: Option<&[u8]>, after: &[u8]) {
    // Each edit one millisecond after the last, so the order is the edit order.
    static CLOCK: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(1);
    let at = CLOCK.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    record_commit(sandbox, path, EditSource::WorkspaceEdit, before, after, at);
    fs::write(sandbox.ws_root().join(path), after).expect("write");
}

#[test]
fn the_text_names_each_file_its_counts_and_its_rows() {
    let sandbox = Sandbox::new("sdr-text");
    edit(&sandbox, "a.txt", Some(b"one\n"), b"two\n");
    edit(&sandbox, "a.txt", Some(b"two\n"), b"three\n");
    edit(&sandbox, "new.txt", None, b"hi\n");
    edit(&sandbox, "logo.bin", Some(b"\0\x01"), b"\0\x01\x02");
    let (ok, text) = run_recovery(
        RecoveryCommand::SessionDiff,
        &handle(&sandbox),
        Some(&sandbox.ws),
        0,
    );
    assert!(ok, "{text}");
    let expected = "Session changes: 3 files (net, first recorded version against now)\n\
        a.txt  [+1 −1]  edited\n  @@ -1,1 +1,1 @@\n  -one\n  +three\n\
        new.txt  [+1 −0]  created\n  @@ -0,0 +1,1 @@\n  +hi\n\
        logo.bin  binary · 2 → 3 bytes · not shown";
    assert_eq!(text, expected);
}

#[test]
fn a_file_changed_on_disk_and_the_cuts_are_stated() {
    let sandbox = Sandbox::new("sdr-cut");
    edit(&sandbox, "a.txt", Some(b"one\n"), b"two\n");
    fs::write(sandbox.ws_root().join("a.txt"), b"other\n").expect("write");
    for index in 0..22 {
        edit(&sandbox, &format!("f{index:02}.txt"), Some(b"a\n"), b"b\n");
    }
    let (_, text) = run_recovery(
        RecoveryCommand::SessionDiff,
        &handle(&sandbox),
        Some(&sandbox.ws),
        0,
    );
    assert!(
        text.contains("a.txt  [+1 −1]  edited · changed on disk since Saya's last edit"),
        "{text}"
    );
    assert!(
        text.contains("+3 more files not shown (limit 20)"),
        "{text}"
    );
}

#[test]
fn nothing_changed_says_so_and_names_recovery_when_it_is_off() {
    let sandbox = Sandbox::new("sdr-empty");
    let (ok, text) = run_recovery(
        RecoveryCommand::SessionDiff,
        &handle(&sandbox),
        Some(&sandbox.ws),
        0,
    );
    assert!(ok, "{text}");
    assert_eq!(
        text,
        "This session has changed no recorded file. /diff session shows only edits recorded \
         while recovery was on, and recovery is off: /recovery on starts recording. The last \
         turn's changes need no recovery: /diff turn (Ctrl+D) in the full-screen terminal."
    );
}

#[test]
fn without_a_workspace_the_diff_refuses_by_name() {
    let sandbox = Sandbox::new("sdr-unbound");
    let (ok, text) = run_recovery(RecoveryCommand::SessionDiff, &handle(&sandbox), None, 0);
    assert!(!ok);
    assert!(text.contains("No workspace is bound"), "{text}");
}

#[test]
fn the_turn_view_is_the_panes_and_headless_says_where() {
    let sandbox = Sandbox::new("sdr-turn");
    let (ok, text) = run_recovery(
        RecoveryCommand::TurnDiff,
        &handle(&sandbox),
        Some(&sandbox.ws),
        0,
    );
    assert!(ok, "{text}");
    assert!(
        text.contains("interactive") && text.contains("Ctrl+D"),
        "{text}"
    );
}
