//! A small change fits its card: when the body must be cut, the lines the
//! change adds and takes away stay and the context around them goes first — so
//! a job's card, whose absolute path wraps, never shows only the removal.

use super::cards::{BODY_ROWS, approval};
use super::cards_fixture::{FOLDER, SCREEN_ROWS, job_change_question, long_change_question};

fn folded(question: &crate::chat::Question, room: usize) -> Vec<String> {
    approval(question, FOLDER, SCREEN_ROWS)
        .shown_rows(false, room)
        .iter()
        .map(|row| row.text().to_owned())
        .collect()
}

#[test]
fn a_one_line_change_shows_its_removal_and_its_addition_on_a_job_card() {
    let rows = folded(&job_change_question(), 40);
    assert!(
        rows.iter().any(|row| row == "-    return c * 9 / 5"),
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|row| row == "+    return c * 9 / 5 + 32"),
        "{rows:?}"
    );
}

#[test]
fn the_count_names_exactly_what_the_cut_left_out() {
    let question = job_change_question();
    let card = approval(&question, FOLDER, SCREEN_ROWS);
    let shown = card.shown_rows(false, 40);
    let whole = card.shown_rows(true, 40).len();
    let last = shown.last().expect("rows").text().to_owned();
    let left = whole - (shown.len() - 1);
    assert_eq!(last, format!("+{left} more lines"), "{shown:?}");
    assert_eq!(card.withheld(40), left);
}

#[test]
fn a_large_change_is_still_bounded_with_the_count() {
    let rows = folded(&long_change_question(), 90);
    assert_eq!(rows.len(), BODY_ROWS + 1, "{rows:?}");
    assert_eq!(rows.last().map(String::as_str), Some("+8 more lines"));
}
