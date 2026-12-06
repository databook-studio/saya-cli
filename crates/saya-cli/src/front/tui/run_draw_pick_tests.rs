//! The model and provider picker on the composed frame: over the transcript,
//! above the status line, with the composer's draft kept below it.

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::model::Model;
use super::run_draw::{Facts, frame};
use crate::chat::pick::{PickEntry, PickKind, PickList};

fn painted(model: &Model, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("the test backend");
    terminal
        .draw(|area| frame(model, &Facts::default(), area))
        .expect("the frame is painted");
    format!("{}", terminal.backend())
        .lines()
        .map(|row| row.trim_matches('"').to_owned())
        .collect()
}

fn row_of(rows: &[String], needle: &str) -> usize {
    rows.iter()
        .position(|row| row.contains(needle))
        .unwrap_or_else(|| panic!("no row says {needle:?} in {rows:#?}"))
}

#[test]
fn the_open_picker_is_painted_over_the_transcript_and_keeps_the_draft() {
    let mut model = Model::default();
    model.begin_turn(String::from("how many orders did we get?"));
    model.insert("a follow-up");
    model.open_pick(PickList {
        kind: PickKind::Model,
        entries: vec![PickEntry {
            value: "glm-5.2".into(),
            detail: "1.0M ctx · $1.40/$4.40 per 1M".into(),
            current: true,
        }],
        note: None,
    });

    let rows = painted(&model, 100, 30);
    let title = row_of(&rows, "╭ Models");
    let entry = row_of(&rows, "glm-5.2");
    let keys = row_of(&rows, "↵ choose · Esc close");
    let status = row_of(&rows, "? help");
    assert!(title < entry && entry < keys && keys < status, "{rows:#?}");
    assert!(
        status < row_of(&rows, "a follow-up"),
        "the composer keeps its draft below the pane"
    );
}
