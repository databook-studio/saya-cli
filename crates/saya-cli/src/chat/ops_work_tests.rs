//! The words `/work`, `/bg` and `/stop` say, and the rows `/work` prints.
use super::{NOTHING_RUNNING, listing, stop_words};
use crate::commands::coding::{HelperRow, HelperState};
use crate::slash::StopTarget;
use std::time::Duration;

fn row(id: &str, state: HelperState) -> HelperRow {
    HelperRow {
        id: id.to_owned(),
        kind: "explore".to_owned(),
        description: "map the auth module".to_owned(),
        state,
        elapsed: Duration::from_secs(72),
        summary: None,
    }
}

#[test]
fn nothing_running_says_so_and_names_the_command_that_starts_work() {
    assert_eq!(listing(&[], 0), NOTHING_RUNNING);
    assert!(NOTHING_RUNNING.contains("/bg <task>"));
}

#[test]
fn the_listing_prints_the_rows_the_drawer_paints() {
    let rows = [
        row("helper-2", HelperState::Running),
        row("helper-1", HelperState::Done { queued: true }),
    ];
    assert_eq!(
        listing(&rows, 0),
        "Running work:\n  helper-2 \u{b7} explore \u{b7} running 1m12s \u{b7} \"map the auth module\"\n  \
         helper-1 \u{b7} explore \u{b7} done \u{b7} result queued \u{b7} \"map the auth module\""
    );
}

#[test]
fn foreground_helpers_of_the_turn_are_counted_not_listed() {
    assert_eq!(listing(&[], 2), "2 helpers working for the current turn");
    assert!(
        listing(&[row("helper-1", HelperState::Running)], 1)
            .ends_with("\n1 helper working for the current turn")
    );
}

#[test]
fn stop_words_name_what_was_stopped_or_why_nothing_was() {
    assert_eq!(
        stop_words(&StopTarget::All, 2).unwrap(),
        "stopping 2 background helpers"
    );
    assert_eq!(
        stop_words(&StopTarget::All, 1).unwrap(),
        "stopping 1 background helper"
    );
    assert_eq!(
        stop_words(&StopTarget::All, 0).unwrap_err(),
        "no background helper is running"
    );
    assert_eq!(
        stop_words(&StopTarget::Helper("helper-2".into()), 1).unwrap(),
        "stopping helper-2"
    );
    assert_eq!(
        stop_words(&StopTarget::Helper("helper-9".into()), 0).unwrap_err(),
        "no background helper helper-9 is running"
    );
}
