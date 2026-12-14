//! When a build turn is followed by a review of what it changed: only after
//! files changed, only when asked for, never after a review, never over a
//! workspace that cannot be reviewed.

use saya_agent::ToolMetadata;
use saya_config::ReviewAuto;

use super::{changed_files, decide};

fn call(name: &str, status: &str) -> ToolMetadata {
    ToolMetadata {
        name: name.into(),
        status: status.into(),
        ..ToolMetadata::default()
    }
}

const PROMPT: &str = "review prompt";

fn ready() -> Result<String, String> {
    Ok(PROMPT.to_owned())
}

#[test]
fn a_completed_write_family_call_is_a_change() {
    for name in ["write", "edit", "notebook_edit", "delete"] {
        assert!(changed_files(&[call(name, "completed")]), "{name}");
    }
}

#[test]
fn reads_failures_and_denials_are_not_changes() {
    assert!(!changed_files(&[
        call("read", "completed"),
        call("grep", "completed")
    ]));
    assert!(!changed_files(&[
        call("edit", "failed"),
        call("write", "denied")
    ]));
    assert!(!changed_files(&[]));
}

#[test]
fn after_changes_a_changed_turn_is_followed_by_a_review() {
    let tools = [call("edit", "completed")];
    assert_eq!(
        decide(ReviewAuto::AfterChanges, &tools, false, ready()),
        Some(PROMPT.to_owned())
    );
}

#[test]
fn off_never_reviews() {
    let tools = [call("edit", "completed")];
    assert_eq!(decide(ReviewAuto::Off, &tools, false, ready()), None);
}

#[test]
fn a_turn_that_changed_nothing_is_not_reviewed() {
    let tools = [call("read", "completed")];
    assert_eq!(
        decide(ReviewAuto::AfterChanges, &tools, false, ready()),
        None
    );
}

#[test]
fn a_review_turn_is_never_followed_by_a_review() {
    let tools = [call("edit", "completed")];
    assert_eq!(
        decide(ReviewAuto::AfterChanges, &tools, true, ready()),
        None
    );
}

#[test]
fn a_workspace_that_cannot_be_reviewed_is_skipped() {
    let tools = [call("edit", "completed")];
    let refused = Err("no git".to_owned());
    assert_eq!(
        decide(ReviewAuto::AfterChanges, &tools, false, refused),
        None
    );
}
