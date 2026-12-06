use super::{PickEntry, PickKind, PickList, TEXT_ROWS, text};

fn list(count: usize) -> PickList {
    PickList {
        kind: PickKind::Model,
        entries: (0..count)
            .map(|n| PickEntry {
                value: format!("model-{n}"),
                detail: "window unknown · price unknown".into(),
                current: n == 1,
            })
            .collect(),
        note: Some("showing the catalogue".into()),
    }
}

#[test]
fn the_line_adapter_prints_the_list_numbered_with_the_current_mark() {
    let said = text(&list(3));
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines[0], "Models:");
    assert_eq!(lines[1], "   1. model-0 — window unknown · price unknown");
    assert_eq!(lines[2], " * 2. model-1 — window unknown · price unknown");
    assert!(said.contains("showing the catalogue"));
    assert!(said.ends_with("Choose one with `/model <name>`."), "{said}");
}

#[test]
fn the_line_adapter_prints_at_most_text_rows_and_counts_the_rest() {
    let said = text(&list(TEXT_ROWS + 30));
    assert_eq!(said.matches("model-").count(), TEXT_ROWS);
    assert!(said.contains("30 more"), "{said}");
}
