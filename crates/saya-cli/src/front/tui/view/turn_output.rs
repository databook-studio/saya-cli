//! What a step printed, under it in full detail: the agent's bounded copy of
//! the call's output, one row per line in the dim column, each line wrapped to
//! the pane and never cut.

use ratatui::text::{Line, Span};

use super::transcript::TranscriptFacts;
use super::turn_rows::wrapped;
use crate::front::tui::theme::{Token, style};

/// The rows `output` paints, starting `indent` cells in.
pub(super) fn rows(
    output: &str,
    indent: usize,
    facts: &TranscriptFacts,
    content: usize,
) -> Vec<Line<'static>> {
    let room = content.saturating_sub(indent).max(1);
    output
        .lines()
        .flat_map(|line| match line.trim().is_empty() {
            true => vec![String::new()],
            false => wrapped(line, room),
        })
        .map(|row| {
            Line::from(vec![
                Span::raw(" ".repeat(indent)),
                Span::styled(row, style(Token::Dim, facts.scheme)),
            ])
        })
        .collect()
}
