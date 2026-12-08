//! A diff line paints its whole row on a ground, in the changes pane and in the
//! approval panel, and keeps its sign: the ok/bad foreground is on the glyph, the
//! ground behind the line, and context rows stay as they were.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::Color;

use super::changes_fixture::model_with_edits;
use super::model::Model;
use super::run_draw::{Facts, frame};
use super::theme::Scheme;
use super::view::cards_fixture::{FOLDER, change_question};
use crate::interactive::tui::ui::theme::hue;

const WIDTH: u16 = 100;

fn paint(model: &Model, scheme: Scheme) -> Buffer {
    let facts = Facts {
        scheme,
        workspace: FOLDER.map(str::to_owned),
        ..Facts::default()
    };
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, 30)).expect("the test backend");
    terminal
        .draw(|area| frame(model, &facts, area))
        .expect("the frame is painted");
    terminal.backend().buffer().clone()
}

fn row_text(buffer: &Buffer, y: u16) -> String {
    (0..WIDTH).map(|x| buffer[(x, y)].symbol()).collect()
}

fn row_of(buffer: &Buffer, needle: &str) -> u16 {
    (0..buffer.area.height)
        .find(|&y| row_text(buffer, y).contains(needle))
        .unwrap_or_else(|| panic!("no row says {needle:?}"))
}

/// The columns from the row's first glyph to its last: the line as painted.
fn span_of(buffer: &Buffer, y: u16) -> std::ops::RangeInclusive<u16> {
    let text = row_text(buffer, y);
    let first = text.chars().position(|c| c != ' ').unwrap_or(0);
    let last = text.trim_end().chars().count().saturating_sub(1);
    first as u16..=last as u16
}

fn pane() -> Model {
    let mut model = model_with_edits();
    model.open_changes();
    model
}

fn assert_ground(buffer: &Buffer, needle: &str, sign: char, ground: Color, ink: Color) {
    let y = row_of(buffer, needle);
    let columns = span_of(buffer, y);
    assert!(
        columns.clone().count() >= 60,
        "the whole line, not its text"
    );
    for x in columns.clone() {
        assert_eq!(buffer[(x, y)].bg, ground, "column {x} of {needle:?}");
    }
    let glyph = columns
        .clone()
        .find(|&x| buffer[(x, y)].symbol() == sign.to_string())
        .unwrap_or_else(|| panic!("{needle:?} lost its {sign} glyph"));
    assert_eq!(buffer[(glyph, y)].fg, ink, "the glyph keeps its hue");
}

#[test]
fn the_pane_paints_added_and_removed_lines_on_their_grounds() {
    let buffer = paint(&pane(), Scheme::Dark);
    assert_ground(
        &buffer,
        "+return total - discount",
        '+',
        hue::DIFF_ADD_DARK,
        hue::OK_DARK,
    );
    assert_ground(
        &buffer,
        "-return total - discount - discount",
        '-',
        hue::DIFF_REMOVE_DARK,
        hue::BAD_DARK,
    );
}

#[test]
fn the_pane_leaves_titles_and_hunk_rows_without_a_diff_ground() {
    let buffer = paint(&pane(), Scheme::Dark);
    for needle in ["╭ Changed", "notes/todo.md", "Esc close"] {
        let y = row_of(&buffer, needle);
        for x in 0..WIDTH {
            let bg = buffer[(x, y)].bg;
            assert!(
                bg != hue::DIFF_ADD_DARK && bg != hue::DIFF_REMOVE_DARK,
                "{needle:?} column {x} carries a diff ground"
            );
        }
    }
}

#[test]
fn the_light_pane_uses_the_pale_grounds() {
    let buffer = paint(&pane(), Scheme::Light);
    assert_ground(
        &buffer,
        "+return total - discount",
        '+',
        hue::DIFF_ADD_LIGHT,
        hue::OK_LIGHT,
    );
    assert_ground(
        &buffer,
        "-return total - discount - discount",
        '-',
        hue::DIFF_REMOVE_LIGHT,
        hue::BAD_LIGHT,
    );
}

#[test]
fn the_colourblind_pane_uses_blue_and_orange_grounds() {
    let buffer = paint(&pane(), Scheme::DarkColourblind);
    assert_ground(
        &buffer,
        "+return total - discount",
        '+',
        hue::DIFF_ADD_DARK_CB,
        hue::OK_DARK_CB,
    );
    assert_ground(
        &buffer,
        "-return total - discount - discount",
        '-',
        hue::DIFF_REMOVE_DARK_CB,
        hue::BAD_DARK_CB,
    );
}

#[test]
fn with_colour_off_a_diff_row_paints_no_colour_and_keeps_its_glyph() {
    let buffer = paint(&pane(), Scheme::NoColour);
    for (needle, sign) in [
        ("+return total - discount", '+'),
        ("-return total - discount - discount", '-'),
    ] {
        let y = row_of(&buffer, needle);
        assert!(row_text(&buffer, y).contains(sign));
        for x in 0..WIDTH {
            let cell = &buffer[(x, y)];
            assert_eq!(cell.bg, Color::Reset, "{needle:?} column {x}");
            assert_eq!(cell.fg, Color::Reset, "{needle:?} column {x}");
        }
    }
}

#[test]
fn the_ansi_theme_paints_named_colours_and_no_ground() {
    let buffer = paint(&pane(), Scheme::Ansi);
    for y in 0..buffer.area.height {
        for x in 0..WIDTH {
            let cell = &buffer[(x, y)];
            assert!(
                !matches!(cell.fg, Color::Rgb(..) | Color::Indexed(_)),
                "({x},{y})"
            );
            assert!(
                !matches!(cell.bg, Color::Rgb(..) | Color::Indexed(_)),
                "({x},{y})"
            );
        }
    }
    let y = row_of(&buffer, "+return total - discount");
    let plus = (0..WIDTH)
        .find(|&x| buffer[(x, y)].symbol() == "+")
        .unwrap();
    assert_eq!(buffer[(plus, y)].fg, Color::Green);
}

#[test]
fn the_approval_panel_paints_the_change_on_its_grounds() {
    let mut model = Model::default();
    model.begin_turn(String::from("tighten the pricing tests"));
    model.ask(change_question());
    let buffer = paint(&model, Scheme::Dark);
    assert_ground(
        &buffer,
        "+    return total - discount",
        '+',
        hue::DIFF_ADD_DARK,
        hue::OK_DARK,
    );
    assert_ground(
        &buffer,
        "-    return total - discount - discount",
        '-',
        hue::DIFF_REMOVE_DARK,
        hue::BAD_DARK,
    );
    let title = row_of(&buffer, "Allow");
    assert_ne!(buffer[(5, title)].bg, hue::DIFF_ADD_DARK);
}
