//! The package trust card: a project lock names a package the user has not
//! trusted, and this pane asks once. The words come from the shared package
//! wording ([`render::card_lines`]); the box and its cell arithmetic are
//! [`super::palette_frame`]'s, as the workspace question's are.

use super::composer::{Row, Run};
use super::palette_frame::{MIN_WIDTH, content, frame};
use crate::front::tui::theme::{Charset, Glyph, Token};
use crate::interactive::tui::wrap::wrap_cells;
use crate::plugins::packages::lock::Entry;
use crate::plugins::packages::render::card_lines;

pub(crate) const TITLE: &str = " trust this package? ";

/// The answers row: the two keys this pane reads.
pub(crate) const ANSWERS: &str = "[y] fetch and trust    [n] leave it out";

/// The rows the pane is drawn in, borders included.
pub(crate) const ROWS: usize = 10;

/// The pane at `width` columns and `height` rows, top border first. Exactly
/// `height` rows come back: the lines wrapped to the inner width, the answers
/// row, and the borders, padded when there is room and cut when there is not.
pub(crate) fn rows(entry: &Entry, width: usize, height: usize, charset: Charset) -> Vec<Row> {
    if height == 0 {
        return Vec::new();
    }
    let width = width.max(MIN_WIDTH);
    let room = width.saturating_sub(4);
    let title = vec![Run {
        text: TITLE.to_owned(),
        token: Token::Warn,
    }];
    let mut out = vec![frame(
        Glyph::TopLeft,
        Glyph::TopRight,
        title,
        width,
        charset,
    )];
    for line in card_lines(entry) {
        for piece in wrap_cells(&line, room) {
            out.push(content(
                vec![Run {
                    text: piece,
                    token: Token::Fg,
                }],
                width,
                charset,
            ));
        }
    }
    out.push(content(Vec::new(), width, charset));
    out.push(content(
        vec![Run {
            text: ANSWERS.to_owned(),
            token: Token::Warn,
        }],
        width,
        charset,
    ));
    // The answers row survives a short pane: keep the top, the answers and the
    // bottom edge, and drop lines from the middle.
    let bottom = frame(
        Glyph::BottomLeft,
        Glyph::BottomRight,
        Vec::new(),
        width,
        charset,
    );
    while out.len() + 1 > height && out.len() > 3 {
        out.remove(out.len() - 3);
    }
    while out.len() + 1 < height {
        out.insert(out.len() - 1, content(Vec::new(), width, charset));
    }
    out.push(bottom);
    out.truncate(height);
    out
}
