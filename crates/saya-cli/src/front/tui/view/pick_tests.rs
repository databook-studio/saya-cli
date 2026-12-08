//! The `/model` and `/provider` picker's state: the filter, the bounds, and
//! the choice being the typed command.

use super::pick::{PickPane, QUERY_MAX};
use crate::chat::pick::{DISPLAY_ENTRIES, MAX_ENTRIES, PickEntry, PickKind, PickList};
use crate::slash::{SlashCommand, parse_slash_command};

fn entry(value: &str, current: bool) -> PickEntry {
    PickEntry {
        value: value.into(),
        detail: String::new(),
        current,
    }
}

fn pane(kind: PickKind, values: &[&str], current: Option<&str>) -> PickPane {
    PickPane::new(PickList {
        kind,
        entries: values
            .iter()
            .map(|value| entry(value, Some(*value) == current))
            .collect(),
        note: None,
    })
}

fn typed(pane: &mut PickPane, text: &str) {
    for character in text.chars() {
        pane.type_char(character);
    }
}

fn shown(pane: &PickPane) -> Vec<&str> {
    pane.visible()
        .iter()
        .map(|entry| entry.value.as_str())
        .collect()
}

#[test]
fn the_pane_opens_on_the_entry_in_force() {
    let pane = pane(PickKind::Model, &["a", "b", "c"], Some("b"));
    assert_eq!(pane.selected(), 1);
}

#[test]
fn typing_filters_case_insensitively_and_backspace_widens_again() {
    let mut pane = pane(PickKind::Model, &["glm-5.2", "GPT-4o", "claude"], None);
    typed(&mut pane, "G");
    assert_eq!(shown(&pane), ["glm-5.2", "GPT-4o"]);
    typed(&mut pane, "lm");
    assert_eq!(shown(&pane), ["glm-5.2"]);
    pane.backspace();
    pane.backspace();
    assert_eq!(shown(&pane), ["glm-5.2", "GPT-4o"]);
}

#[test]
fn the_selection_stays_inside_what_the_filter_leaves() {
    let mut pane = pane(PickKind::Model, &["a1", "a2", "b1"], None);
    pane.down();
    pane.down();
    pane.down();
    assert_eq!(pane.selected(), 2, "never past the last row");
    typed(&mut pane, "a");
    assert_eq!(pane.selected(), 0, "a new filter starts at the top");
    pane.up();
    assert_eq!(pane.selected(), 0, "never above the first row");
}

#[test]
fn the_filter_is_bounded() {
    let mut pane = pane(PickKind::Model, &["a"], None);
    typed(&mut pane, &"x".repeat(QUERY_MAX * 3));
    assert_eq!(pane.query().chars().count(), QUERY_MAX);
}

#[test]
fn a_list_longer_than_the_cap_is_cut_when_the_pane_takes_it() {
    let values: Vec<String> = (0..MAX_ENTRIES + 50).map(|n| format!("m{n}")).collect();
    let refs: Vec<&str> = values.iter().map(String::as_str).collect();
    let pane = pane(PickKind::Model, &refs, None);
    assert_eq!(pane.list.entries.len(), MAX_ENTRIES);
}

#[test]
fn the_filter_reaches_entries_past_the_displayed_rows() {
    let values: Vec<String> = (0..DISPLAY_ENTRIES + 100)
        .map(|n| format!("m{n}"))
        .collect();
    let refs: Vec<&str> = values.iter().map(String::as_str).collect();
    let mut pane = pane(PickKind::Model, &refs, None);
    assert_eq!(pane.visible().len(), DISPLAY_ENTRIES, "display is capped");
    let last = format!("m{}", DISPLAY_ENTRIES + 99);
    typed(&mut pane, &last);
    assert_eq!(shown(&pane), [last.as_str()]);
}

#[test]
fn a_filter_never_shows_more_than_the_display_size() {
    let values: Vec<String> = (0..DISPLAY_ENTRIES + 100)
        .map(|n| format!("m{n}"))
        .collect();
    let refs: Vec<&str> = values.iter().map(String::as_str).collect();
    let mut pane = pane(PickKind::Model, &refs, None);
    typed(&mut pane, "m");
    assert_eq!(pane.visible().len(), DISPLAY_ENTRIES);
}

#[test]
fn choosing_a_row_is_the_typed_command_for_either_kind() {
    for (kind, word) in [(PickKind::Model, "model"), (PickKind::Provider, "provider")] {
        let mut pane = pane(kind, &["one", "two"], None);
        pane.down();
        let line = format!("/{word} two");
        assert_eq!(
            pane.chosen(),
            Some(parse_slash_command(&line).unwrap().unwrap())
        );
    }
}

#[test]
fn a_model_filter_that_matches_nothing_chooses_what_was_typed() {
    let mut pane = pane(PickKind::Model, &["a"], None);
    typed(&mut pane, "my-gateway/model");
    assert!(pane.visible().is_empty());
    assert_eq!(
        pane.chosen(),
        Some(SlashCommand::Model(Some("my-gateway/model".into())))
    );
}

#[test]
fn a_provider_filter_that_matches_nothing_chooses_nothing() {
    let mut pane = pane(PickKind::Provider, &["groq"], None);
    typed(&mut pane, "nope");
    assert_eq!(pane.chosen(), None);
}
