//! The `/model` and `/provider` picker's rows: the entries the filter left,
//! the list's one note, and the keys.
//!
//! One pure function — the pane, a width and a height — and the rows to paint.
//! The chrome and the cell arithmetic are [`super::palette_frame`]'s.

use super::composer::{Row, Run};
use super::palette_frame::{MIN_WIDTH, content, enter, fit, fit_words, frame, sep};
use super::pick::PickPane;
use crate::chat::pick::{PickEntry, PickKind};
use crate::front::tui::theme::{Charset, Glyph, Token, glyph};
use crate::interactive::tui::wrap::cell_width;

/// The rows the pane takes at most.
pub(crate) const ROWS: usize = 14;

/// The widest value column; a longer identifier is cut with an ellipsis.
const VALUE_MAX: usize = 40;

/// What the border says while nothing is typed.
const FILTER_HINT: &str = "type to filter";

/// The pane at `width` columns and `height` rows, top border first.
///
/// The chrome takes three rows — the top border, the note row and the bottom
/// border — and the list gets what is left, scrolled to keep the selection on
/// screen.
pub(crate) fn rows(pane: &PickPane, width: usize, height: usize) -> Vec<Row> {
    if height == 0 {
        return Vec::new();
    }
    let width = width.max(MIN_WIDTH);
    let charset = pane.charset;
    let room = width.saturating_sub(4);
    let visible = pane.visible();
    let list_rows = height.saturating_sub(3);
    let mut body: Vec<Vec<Run>> = Vec::new();
    if visible.is_empty() {
        body.push(unmatched(pane, charset));
    } else {
        let start = window(pane.selected(), visible.len(), list_rows);
        let column = value_column(&visible, start, list_rows);
        for (offset, entry) in visible.iter().enumerate().skip(start).take(list_rows) {
            body.push(entry_row(
                entry,
                offset == pane.selected(),
                column,
                room,
                charset,
            ));
        }
    }
    let mut out = vec![top(pane, width, charset)];
    for runs in body.into_iter().take(list_rows) {
        out.push(content(runs, width, charset));
    }
    while out.len() < 1 + list_rows {
        out.push(content(Vec::new(), width, charset));
    }
    out.push(content(note(pane, room), width, charset));
    out.push(bottom(width, charset));
    out.truncate(height);
    out
}

/// The top border: the pane's name, and the filter (or what to do with it).
fn top(pane: &PickPane, width: usize, charset: Charset) -> Row {
    let mark = glyph(Glyph::Rule, charset);
    let mut label = vec![Run {
        text: pane.kind().title().to_owned(),
        token: Token::Accent,
    }];
    if pane.query().is_empty() {
        label.push(Run {
            text: format!(" {mark} {FILTER_HINT}"),
            token: Token::Dim,
        });
    } else {
        label.push(Run {
            text: format!(" {mark} > "),
            token: Token::Dim,
        });
        label.push(Run {
            text: pane.query().to_owned(),
            token: Token::Fg,
        });
    }
    frame(Glyph::TopLeft, Glyph::TopRight, label, width, charset)
}

/// The bottom border: the keys the pane reads.
fn bottom(width: usize, charset: Charset) -> Row {
    let mark = sep(charset);
    frame(
        Glyph::BottomLeft,
        Glyph::BottomRight,
        vec![Run {
            text: format!("{} choose {mark} Esc close", enter(charset)),
            token: Token::Dim,
        }],
        width,
        charset,
    )
}

/// One entry's row: the selection mark, the mark of the entry in force, its
/// value and what the list says about it.
fn entry_row(
    entry: &PickEntry,
    selected: bool,
    column: usize,
    room: usize,
    charset: Charset,
) -> Vec<Run> {
    let token = if selected { Token::Focus } else { Token::Fg };
    let marker = if selected {
        glyph(Glyph::Selected, charset)
    } else {
        " "
    };
    let current = if entry.current {
        glyph(Glyph::Bullet, charset)
    } else {
        " "
    };
    let value = fit(&entry.value, column);
    let pad = column.saturating_sub(cell_width(&value));
    let fixed = 4 + column + 2;
    let detail = ascii_if(&entry.detail, charset);
    vec![
        Run {
            text: format!("{marker} {current} {value}{}  ", " ".repeat(pad)),
            token,
        },
        Run {
            text: fit_words(&detail, room.saturating_sub(fixed)),
            token: Token::Dim,
        },
    ]
}

/// The row that stands in for an empty list: what matched nothing and, for a
/// model, that `↵` still applies the typed name.
fn unmatched(pane: &PickPane, charset: Charset) -> Vec<Run> {
    let word = match pane.kind() {
        PickKind::Model => "model",
        PickKind::Provider => "provider",
    };
    let mut text = format!("no {word} matches");
    if pane.kind() == PickKind::Model && !pane.query().trim().is_empty() {
        text.push_str(&format!(
            " {} {} uses \"{}\"",
            sep(charset),
            enter(charset),
            pane.query().trim()
        ));
    }
    vec![Run {
        text,
        token: Token::Dim,
    }]
}

/// The list's one note, or nothing.
fn note(pane: &PickPane, room: usize) -> Vec<Run> {
    match &pane.list.note {
        Some(words) => vec![Run {
            text: fit_words(&ascii_if(words, pane.charset), room),
            token: Token::Dim,
        }],
        None => Vec::new(),
    }
}

/// `text` with the separator dot in the glyph set in force.
fn ascii_if(text: &str, charset: Charset) -> String {
    match charset {
        Charset::Utf8 => text.to_owned(),
        Charset::Ascii => text.replace('·', "-").replace('—', "-"),
    }
}

/// The first list row drawn: the selection kept on screen, never past the end.
fn window(selected: usize, len: usize, visible: usize) -> usize {
    if visible == 0 {
        return 0;
    }
    selected
        .saturating_sub(visible - 1)
        .min(len.saturating_sub(visible))
}

/// The widest value the drawn rows hold, so the details line up.
fn value_column(entries: &[&PickEntry], start: usize, visible: usize) -> usize {
    entries
        .iter()
        .skip(start)
        .take(visible)
        .map(|entry| cell_width(&entry.value))
        .max()
        .unwrap_or(0)
        .min(VALUE_MAX)
}
