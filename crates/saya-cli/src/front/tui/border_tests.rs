//! Rules and box edges paint the neutral border grey; the accent stays on the
//! title, and with colour off the border is dimmed as it was.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

use super::changes_fixture::model_with_edits;
use super::model::Model;
use super::run_draw::{Facts, frame};
use super::theme::Scheme;
use crate::interactive::tui::ui::theme::hue;

fn paint(model: &Model, scheme: Scheme) -> Buffer {
    let facts = Facts {
        scheme,
        ..Facts::default()
    };
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).expect("the test backend");
    terminal
        .draw(|area| frame(model, &facts, area))
        .expect("the frame is painted");
    terminal.backend().buffer().clone()
}

fn find(buffer: &Buffer, symbol: &str) -> (u16, u16) {
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            if buffer[(x, y)].symbol() == symbol {
                return (x, y);
            }
        }
    }
    panic!("no cell paints {symbol:?}");
}

#[test]
fn the_pane_frame_is_border_grey_and_its_title_the_accent() {
    let mut model = model_with_edits();
    model.open_changes();
    let buffer = paint(&model, Scheme::Dark);
    let (x, y) = find(&buffer, "╭");
    assert_eq!(buffer[(x, y)].fg, hue::BORDER_DARK, "the corner");
    assert_eq!(buffer[(x + 2, y)].fg, hue::ACCENT_DARK, "the title");
    let (x, y) = find(&buffer, "╰");
    assert_eq!(buffer[(x, y)].fg, hue::BORDER_DARK, "the lower corner");
}

#[test]
fn the_composer_frame_is_border_grey() {
    let buffer = paint(&Model::default(), Scheme::Light);
    let (x, y) = find(&buffer, "╭");
    assert_eq!(buffer[(x, y)].fg, hue::BORDER_LIGHT);
}

#[test]
fn colour_off_and_ansi_dim_the_border() {
    let buffer = paint(&Model::default(), Scheme::NoColour);
    let (x, y) = find(&buffer, "╭");
    assert_eq!(buffer[(x, y)].fg, Color::Reset);
    assert!(buffer[(x, y)].modifier.contains(Modifier::DIM));
    let buffer = paint(&Model::default(), Scheme::Ansi);
    let (x, y) = find(&buffer, "╭");
    assert_eq!(buffer[(x, y)].fg, Color::Reset);
    assert!(buffer[(x, y)].modifier.contains(Modifier::DIM));
}
