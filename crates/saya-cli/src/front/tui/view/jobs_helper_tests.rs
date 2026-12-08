//! Background helpers in the running-work drawer: the title, a row per state
//! in words first and glyph second, the key row for a helper, the stop
//! confirm, and what `↵` reads.

use super::composer::Row;
use super::jobs::{Drawer, Kind, TITLE};
use super::jobs_fixture::{helper_done, helper_drawer, helper_running};
use super::jobs_rows::{SIDE_WIDTH, rows};
use crate::front::tui::theme::Charset;

fn text(row: &Row) -> String {
    row.runs.iter().map(|run| run.text.as_str()).collect()
}

fn painted(drawer: &Drawer, charset: Charset) -> Vec<String> {
    rows(drawer, 80.max(SIDE_WIDTH), 9, charset)
        .iter()
        .map(text)
        .collect()
}

#[test]
fn the_pane_is_titled_running_work() {
    assert_eq!(TITLE, "Running work");
    let lines = painted(&helper_drawer(), Charset::Utf8);
    assert!(lines[0].contains("Running work"), "{lines:#?}");
}

#[test]
fn every_helper_state_is_said_in_words_with_its_mark() {
    let body = painted(&helper_drawer(), Charset::Utf8).join("\n");
    for expected in [
        "● helper-2 · explore · running 1m12s · \"map the auth module\"",
        "⏸ helper-3 · explore · waiting for your approval · \"read the lockfile\"",
        "✓ helper-1 · explore · done · result queued · \"find the entry point\"",
        "■ helper-4 · explore · stopped · \"scan the logs\"",
        "✗ helper-5 · explore · failed: provider_error · \"summarise the tests\"",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
}

#[test]
fn the_ascii_pane_keeps_the_words_and_swaps_the_marks() {
    let body = painted(&helper_drawer(), Charset::Ascii).join("\n");
    assert!(
        body.contains("* helper-2 · explore · running 1m12s"),
        "{body}"
    );
    assert!(
        body.contains("[||] helper-3 · explore · waiting for your approval"),
        "{body}"
    );
    assert!(body.contains("[ok] helper-1"), "{body}");
    assert!(body.contains("failed: provider_error"), "{body}");
}

#[test]
fn a_helper_row_offers_stop_where_a_job_row_offers_cancel() {
    let drawer = Drawer::new(vec![helper_running()]);
    let keys = painted(&drawer, Charset::Utf8);
    let last = keys.last().unwrap();
    assert!(last.contains("x stop"), "{keys:#?}");
    assert!(!last.contains("x cancel"), "{keys:#?}");
}

#[test]
fn the_confirm_for_a_helper_asks_to_stop_it() {
    let mut drawer = Drawer::new(vec![helper_running()]);
    drawer.ask_cancel();
    assert_eq!(drawer.ask().as_deref(), Some("stop helper-2? y/n"));
    assert_eq!(drawer.answer(true).as_deref(), Some("helper-2"));
}

#[test]
fn enter_on_a_finished_helper_reads_its_stored_summary() {
    let drawer = Drawer::new(vec![helper_done()]);
    let lines = drawer.detail().expect("a selected row has a detail");
    assert_eq!(
        lines,
        vec![
            "✓ helper-1 · explore · done · result queued · \"find the entry point\"".to_owned(),
            "The entry point is src/main.rs.".to_owned(),
        ]
    );
}

#[test]
fn enter_on_a_running_helper_says_its_result_is_not_in_yet() {
    let drawer = Drawer::new(vec![helper_running()]);
    let lines = drawer.detail().unwrap();
    assert_eq!(lines.len(), 2);
    assert!(lines[1].contains("still running"), "{lines:?}");
    assert_eq!(drawer.rows[0].kind, Kind::Helper);
}
