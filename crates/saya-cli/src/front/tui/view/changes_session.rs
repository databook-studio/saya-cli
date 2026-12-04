//! The whole-session body of the changes pane (`/diff`): the title line, one
//! header per file and its rows, and the line that says how many files were
//! left out. The words are [`crate::commands::recovery::SessionDiff`]'s own, so
//! the pane and the slash command's text read the same.

use super::super::composer::{Row, Run};
use super::super::palette_frame::content;
use super::signed;
use crate::commands::recovery::SessionDiff;
use crate::front::tui::theme::{Charset, Token};

/// The rows before the window: title, then each file's header and diff rows.
pub(super) fn body(diff: &SessionDiff, width: usize, charset: Charset) -> Vec<Row> {
    let dim = |text: String| {
        content(
            vec![Run {
                text,
                token: Token::Dim,
            }],
            width,
            charset,
        )
    };
    let mut rows = vec![dim(diff.title())];
    for file in &diff.files {
        let header = file.header();
        let (path, rest) = header.split_once("  ").unwrap_or((&header, ""));
        rows.push(content(
            vec![
                Run {
                    text: path.to_owned(),
                    token: Token::Accent,
                },
                Run {
                    text: format!("  {rest}"),
                    token: Token::Dim,
                },
            ],
            width,
            charset,
        ));
        rows.extend(
            file.rows()
                .iter()
                .map(|row| content(vec![signed(row.clone())], width, charset)),
        );
    }
    rows.extend(diff.withheld().map(dim));
    rows
}
