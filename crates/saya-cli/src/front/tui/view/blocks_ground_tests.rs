//! The edit block's diff rows paint a ground behind the whole row and keep the
//! sign's own hue; context rows and every other scheme are as they were.

use ratatui::style::Color;
use ratatui::text::Line;

use super::blocks_fixture::{edit, turn_of};
use super::transcript_fixture::{ELAPSED, facts, words};
use super::turn;
use crate::front::tui::theme::Scheme;
use crate::front::view::Entry;
use crate::interactive::tui::ui::theme::hue;

fn lines_in(scheme: Scheme) -> Vec<Line<'static>> {
    let mut held = facts(ELAPSED);
    held.scheme = scheme;
    turn::rows(0, &turn_of(Entry::Edit(edit())), ELAPSED, &held, 100)
}

fn line_with<'a>(lines: &'a [Line<'static>], needle: &str) -> &'a Line<'static> {
    lines
        .iter()
        .find(|line| words(line).contains(needle))
        .unwrap_or_else(|| panic!("no row says {needle:?}"))
}

fn sign_fg(line: &Line<'static>, sign: &str) -> Option<Color> {
    line.spans
        .iter()
        .find(|span| span.content.as_ref() == sign)
        .and_then(|span| span.style.fg)
}

#[test]
fn added_and_removed_rows_paint_a_ground_behind_the_whole_row() {
    let lines = lines_in(Scheme::Dark);
    let added = line_with(&lines, "+    return total - discount");
    assert_eq!(added.style.bg, Some(hue::DIFF_ADD_DARK));
    assert_eq!(sign_fg(added, "+"), Some(hue::OK_DARK));
    let removed = line_with(&lines, "-    return total - discount - discount");
    assert_eq!(removed.style.bg, Some(hue::DIFF_REMOVE_DARK));
    assert_eq!(sign_fg(removed, "-"), Some(hue::BAD_DARK));
}

#[test]
fn context_and_header_rows_have_no_ground() {
    let lines = lines_in(Scheme::Dark);
    assert_eq!(line_with(&lines, "discount = total").style.bg, None);
    assert_eq!(line_with(&lines, "Edit pricing.py").style.bg, None);
}

#[test]
fn the_light_rows_use_the_pale_grounds() {
    let lines = lines_in(Scheme::Light);
    let added = line_with(&lines, "+    return total - discount");
    assert_eq!(added.style.bg, Some(hue::DIFF_ADD_LIGHT));
    let removed = line_with(&lines, "-    return total - discount - discount");
    assert_eq!(removed.style.bg, Some(hue::DIFF_REMOVE_LIGHT));
}

#[test]
fn colour_off_and_the_ansi_theme_paint_no_ground() {
    for scheme in [Scheme::NoColour, Scheme::Ansi] {
        let lines = lines_in(scheme);
        for needle in [
            "+    return total - discount",
            "-    return total - discount - discount",
        ] {
            let line = line_with(&lines, needle);
            assert_eq!(line.style.bg, None, "{scheme:?}");
            assert!(
                line.spans.iter().all(|span| span.style.bg.is_none()),
                "{scheme:?}"
            );
        }
    }
}
