//! A step's own output under it in full detail, and nowhere else.

use serde_json::json;

use super::transcript_steps_fixture::{COMMAND, done, facts, rows_in, turn};

fn printed(lines: &[&str]) -> Vec<String> {
    let mut step = done("shell", json!({"command": COMMAND}), "python3 exited 1");
    step.output = Some(lines.join("\n"));
    rows_in(&turn(vec![step]), &facts(true), 100, 60)
}

#[test]
fn full_detail_shows_the_output_under_the_step_line_by_line() {
    let rows = printed(&["FAIL test_pricing", "  expected 4, got 5", "1 failed"]);
    let at = |needle: &str| {
        rows.iter()
            .position(|row| row.contains(needle))
            .unwrap_or_else(|| panic!("{needle:?} is on screen: {rows:?}"))
    };
    assert!(at("python3 exited 1") < at("FAIL test_pricing"), "{rows:?}");
    assert_eq!(
        at("expected 4, got 5"),
        at("FAIL test_pricing") + 1,
        "{rows:?}"
    );
    assert!(
        rows[at("expected 4, got 5")].contains("  expected 4"),
        "a line keeps its own indent: {rows:?}"
    );
}

#[test]
fn compact_layout_does_not_show_the_output() {
    let mut step = done("shell", json!({"command": COMMAND}), "python3 exited 1");
    step.output = Some("FAIL test_pricing".to_owned());
    let rows = rows_in(&turn(vec![step]), &facts(false), 100, 60);
    assert!(
        !rows.iter().any(|row| row.contains("FAIL test_pricing")),
        "{rows:?}"
    );
}

#[test]
fn a_long_output_line_wraps_inside_the_pane() {
    let long = format!("start {}", "word ".repeat(60));
    let rows = printed(&[long.trim_end(), "last line"]);
    assert!(
        rows.iter().all(|row| row.chars().count() <= 100),
        "{rows:?}"
    );
    assert!(rows.iter().any(|row| row.contains("last line")), "{rows:?}");
    assert!(
        rows.iter().filter(|row| row.contains("word")).count() > 1,
        "the long line takes more than one row: {rows:?}"
    );
}

#[test]
fn the_detail_pane_with_a_steps_output_reads_as_this() {
    let rows = printed(&[
        "running 3 tests",
        "test pricing::total ... FAILED",
        "  left: 4",
        " right: 5",
        "1 failed; 2 passed",
    ]);
    insta::assert_snapshot!(rows.join("\n"));
}
