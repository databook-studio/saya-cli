//! The picker's pane, read back as words: both pickers as snapshots, the
//! window that keeps the selection on screen, and the empty and ASCII cases.

use super::pick::PickPane;
use super::pick_rows::rows;
use crate::chat::pick::{ModelSource, PickEntry, PickKind, PickList, models, providers};
use crate::front::tui::theme::Charset;
use saya_config::AiProvider;

fn text(pane: &PickPane, width: usize, height: usize) -> Vec<String> {
    rows(pane, width, height)
        .iter()
        .map(|row| row.text())
        .collect()
}

fn model_pane() -> PickPane {
    let source = ModelSource {
        protocol: AiProvider::OpenaiCompatible,
        preset: Some("zai"),
        current: "glm-5.2".into(),
    };
    PickPane::new(models(
        &source,
        crate::chat::pick::Listing::Failed("HTTP 401".into()),
    ))
}

#[test]
fn the_model_picker_reads_as_this() {
    insta::assert_snapshot!(text(&model_pane(), 100, 14).join("\n"));
}

#[test]
fn the_provider_picker_reads_as_this() {
    let pane = PickPane::new(providers("openai_compatible", None));
    insta::assert_snapshot!(text(&pane, 100, 14).join("\n"));
}

#[test]
fn every_row_is_exactly_the_width_and_the_pane_exactly_the_height() {
    for (width, height) in [(100, 14), (60, 8), (30, 5)] {
        let drawn = text(&model_pane(), width, height);
        assert_eq!(drawn.len(), height);
        for row in &drawn {
            assert_eq!(
                crate::interactive::tui::wrap::cell_width(row),
                width,
                "{row:?}"
            );
        }
    }
}

#[test]
fn the_selected_row_stays_on_screen_and_carries_the_mark() {
    let mut pane = model_pane();
    for _ in 0..30 {
        pane.down();
    }
    let drawn = text(&pane, 100, 8);
    let marked: Vec<&String> = drawn.iter().filter(|row| row.contains('▸')).collect();
    assert_eq!(marked.len(), 1, "{drawn:#?}");
    assert!(
        marked[0].contains(&pane.visible()[pane.selected()].value),
        "{drawn:#?}"
    );
}

#[test]
fn the_filter_is_stated_on_the_border_and_no_match_says_so() {
    let mut pane = model_pane();
    for character in "zzzz".chars() {
        pane.type_char(character);
    }
    let drawn = text(&pane, 100, 8);
    assert!(drawn[0].contains("> zzzz"), "{drawn:#?}");
    assert!(drawn.iter().any(|row| row.contains("no model matches")));
    assert!(drawn.iter().any(|row| row.contains("↵ uses \"zzzz\"")));
}

#[test]
fn a_provider_filter_with_no_match_does_not_offer_to_use_the_text() {
    let mut pane = PickPane::new(providers("ollama", None));
    for character in "zzzz".chars() {
        pane.type_char(character);
    }
    let drawn = text(&pane, 100, 8);
    assert!(drawn.iter().any(|row| row.contains("no provider matches")));
    assert!(!drawn.iter().any(|row| row.contains("uses")));
}

#[test]
fn the_ascii_set_draws_no_unicode_borders_or_marks() {
    let mut pane = model_pane();
    pane.charset = Charset::Ascii;
    for row in text(&pane, 100, 8) {
        assert!(row.is_ascii(), "{row:?}");
    }
}

#[test]
fn the_list_note_is_the_one_line_above_the_keys() {
    let pane = PickPane::new(PickList {
        kind: PickKind::Model,
        entries: vec![PickEntry {
            value: "a".into(),
            detail: "window unknown · price unknown".into(),
            current: true,
        }],
        note: Some(
            "could not list the provider's models (timed out); showing the catalogue".into(),
        ),
    });
    let drawn = text(&pane, 100, 8);
    assert!(
        drawn[drawn.len() - 2].contains("could not list the provider's models"),
        "{drawn:#?}"
    );
}
