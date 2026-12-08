//! The status row's `bg N`: shown only while background helpers work, kept
//! longer than the meter on a narrow row, and gone when none runs.

use super::status::{StatusFacts, status_line};
use super::status_fixture::{full, metered, row};

fn with_background(facts: StatusFacts, count: usize) -> StatusFacts {
    StatusFacts {
        background: count,
        ..facts
    }
}

#[test]
fn no_segment_is_shown_while_no_helper_works() {
    let line = row(&status_line(&with_background(full(), 0), 120));
    assert!(!line.contains("bg"), "{line}");
}

#[test]
fn the_row_counts_the_helpers_that_work() {
    let line = row(&status_line(&with_background(full(), 2), 120));
    assert!(line.contains("bg 2"), "{line}");
}

#[test]
fn the_meter_goes_before_the_count_on_a_narrow_row() {
    let facts = with_background(metered(), 1);
    let wide = row(&status_line(&facts, 120));
    assert!(wide.contains("bg 1") && wide.contains("ctx"), "{wide}");
    // Narrowing the row one cell at a time, the meter is the first to leave.
    let first_without_meter = (20..120)
        .rev()
        .map(|width| row(&status_line(&facts, width)))
        .find(|line| !line.contains("ctx"))
        .expect("a narrow enough row drops the meter");
    assert!(
        first_without_meter.contains("bg 1"),
        "the count outlives the meter: {first_without_meter}"
    );
}
