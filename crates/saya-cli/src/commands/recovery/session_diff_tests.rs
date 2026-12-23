//! The whole-session diff over a real per-edit store: net diffs, the cases that
//! show nothing, binary files, files changed on disk, and both bounds.

use std::fs;

use saya_types::EditSource;

use super::session_diff::{MAX_FILES, MAX_ROW_BYTES};
use super::testing::{SESSION, Sandbox, record_commit};
use super::*;

/// Records an edit that took `path` from `before` to `after`, and leaves the
/// file holding `after`, as the file tools do.
fn edit(sandbox: &Sandbox, path: &str, before: Option<&[u8]>, after: &[u8]) {
    // Each edit one millisecond after the last, so the order is the edit order.
    static CLOCK: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(1);
    let at = CLOCK.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    edit_at(sandbox, at, path, before, after);
}

/// The same, stamped at `at`: the store keeps whole milliseconds.
fn edit_at(sandbox: &Sandbox, at: i64, path: &str, before: Option<&[u8]>, after: &[u8]) {
    record_commit(sandbox, path, EditSource::WorkspaceEdit, before, after, at);
    fs::write(sandbox.ws_root().join(path), after).expect("the file must write");
}

fn diff_of(sandbox: &Sandbox) -> SessionDiff {
    session_diff(&sandbox.store, SESSION, &sandbox.ws).expect("the diff must build")
}

fn rows_of(file: &FileChange) -> (&[String], usize, usize) {
    match &file.body {
        Body::Rows {
            rows,
            added,
            removed,
        } => (rows, *added, *removed),
        other => panic!("expected rows, found {other:?}"),
    }
}

#[test]
fn two_edits_of_one_file_are_one_net_diff_from_the_first_pre_image() {
    let sandbox = Sandbox::new("sd-net");
    // Both edits land in one millisecond: the bytes chain, not the clock, say
    // which came first.
    edit_at(&sandbox, 7, "a.txt", Some(b"one\n"), b"two\n");
    edit_at(&sandbox, 7, "a.txt", Some(b"two\n"), b"three\n");
    let diff = diff_of(&sandbox);
    assert_eq!(diff.files.len(), 1, "one file, one entry");
    let (rows, added, removed) = rows_of(&diff.files[0]);
    assert_eq!((added, removed), (1, 1));
    assert!(rows.iter().any(|row| row == "-one"), "{rows:?}");
    assert!(rows.iter().any(|row| row == "+three"), "{rows:?}");
    assert!(!rows.iter().any(|row| row.contains("two")), "{rows:?}");
    assert_eq!(diff.files[0].fate, Fate::Edited);
    assert!(!diff.files[0].on_disk);
}

#[test]
fn a_file_created_then_removed_shows_nothing() {
    let sandbox = Sandbox::new("sd-gone");
    edit(&sandbox, "tmp.txt", None, b"scratch\n");
    fs::remove_file(sandbox.ws_root().join("tmp.txt")).expect("remove");
    assert_eq!(diff_of(&sandbox), SessionDiff::default());
}

#[test]
fn an_edit_put_back_as_it_was_shows_nothing() {
    let sandbox = Sandbox::new("sd-back");
    edit(&sandbox, "a.txt", Some(b"one\n"), b"two\n");
    edit(&sandbox, "a.txt", Some(b"two\n"), b"one\n");
    assert_eq!(diff_of(&sandbox), SessionDiff::default());
}

#[test]
fn created_and_deleted_files_say_so() {
    let sandbox = Sandbox::new("sd-fate");
    // Stamped before the delete below: the shared clock's next tick depends on
    // which tests ran first.
    edit_at(&sandbox, 1, "new.txt", None, b"hello\n");
    record_commit(
        &sandbox,
        "old.txt",
        EditSource::WorkspaceEdit,
        Some(b"bye\n"),
        b"",
        2,
    );
    let diff = diff_of(&sandbox);
    let fates: Vec<(&str, Fate)> = diff
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.fate))
        .collect();
    assert_eq!(
        fates,
        [("new.txt", Fate::Created), ("old.txt", Fate::Deleted)]
    );
    assert_eq!(rows_of(&diff.files[0]).1, 1);
    assert_eq!(rows_of(&diff.files[1]).2, 1);
}

#[test]
fn a_binary_file_is_named_with_sizes_and_not_shown() {
    let sandbox = Sandbox::new("sd-bin");
    edit(
        &sandbox,
        "logo.png",
        Some(b"\x89PNG\0\x01"),
        b"\x89PNG\0\x01\x02\x03",
    );
    let diff = diff_of(&sandbox);
    assert_eq!(diff.files.len(), 1);
    assert_eq!(
        diff.files[0].body,
        Body::Binary {
            before_bytes: 6,
            now_bytes: 8
        }
    );
}

#[test]
fn a_file_changed_outside_saya_is_marked_on_disk() {
    let sandbox = Sandbox::new("sd-disk");
    edit(&sandbox, "a.txt", Some(b"one\n"), b"two\n");
    fs::write(sandbox.ws_root().join("a.txt"), b"edited elsewhere\n").expect("write");
    let diff = diff_of(&sandbox);
    assert!(diff.files[0].on_disk, "{:?}", diff.files[0]);
    let (rows, _, _) = rows_of(&diff.files[0]);
    assert!(
        rows.iter().any(|row| row == "+edited elsewhere"),
        "{rows:?}"
    );
}

#[test]
fn files_past_the_cap_are_counted_not_read() {
    let sandbox = Sandbox::new("sd-cap");
    for index in 0..MAX_FILES + 5 {
        edit(&sandbox, &format!("f{index:02}.txt"), Some(b"a\n"), b"b\n");
    }
    let diff = diff_of(&sandbox);
    assert_eq!(diff.files.len(), MAX_FILES);
    assert_eq!(diff.more_files, 5);
}

#[test]
fn rows_past_the_byte_budget_keep_their_counts() {
    let sandbox = Sandbox::new("sd-bytes");
    let old: String = (0..60)
        .map(|n| format!("old line {n} {}\n", "x".repeat(80)))
        .collect();
    let new: String = (0..60)
        .map(|n| format!("new line {n} {}\n", "y".repeat(80)))
        .collect();
    for index in 0..MAX_FILES {
        edit(
            &sandbox,
            &format!("big{index:02}.txt"),
            Some(old.as_bytes()),
            new.as_bytes(),
        );
    }
    let diff = diff_of(&sandbox);
    let shown: usize = diff
        .files
        .iter()
        .filter_map(|file| match &file.body {
            Body::Rows { rows, .. } => Some(rows.iter().map(String::len).sum::<usize>()),
            _ => None,
        })
        .sum();
    assert!(shown <= MAX_ROW_BYTES, "{shown} bytes shown");
    assert!(diff.cut_files() > 0, "some files must be cut");
    assert!(
        diff.files.iter().all(|f| match f.body {
            Body::Cut { added, removed } => added == 60 && removed == 60,
            _ => true,
        }),
        "a cut file still states its whole change"
    );
}

#[test]
fn files_edited_in_one_millisecond_list_by_name() {
    let sandbox = Sandbox::new("sd-order");
    for name in ["c.txt", "a.txt", "b.txt"] {
        edit_at(&sandbox, 5, name, Some(b"x\n"), b"y\n");
    }
    let diff = diff_of(&sandbox);
    let names: Vec<&str> = diff.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, ["a.txt", "b.txt", "c.txt"]);
}
