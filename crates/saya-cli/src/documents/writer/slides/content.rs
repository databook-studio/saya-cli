//! The content parted into slides, and each slide's into what stands on it.

use super::super::markdown::Block;
use super::super::spans::{Span, words};

/// One line of a slide's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Line {
    pub spans: Vec<Span>,
    pub kind: Mark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    None,
    Strong,
    Quote,
    Code,
    Bullet(usize),
    /// How deep, and the number it has in its list.
    Number(usize, u32),
}

/// What stands on a slide, from top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Piece {
    Line(Line),
    Table(Vec<Vec<Vec<Span>>>, bool),
}

#[derive(Debug, Default)]
pub(super) struct Slide {
    pub title: Vec<Span>,
    pub pieces: Vec<Piece>,
    /// What is said with it, line by line.
    pub notes: Vec<String>,
}

impl Slide {
    fn is_empty(&self) -> bool {
        words(&self.title).trim().is_empty() && self.pieces.is_empty() && self.notes.is_empty()
    }
}

/// The word a paragraph starts with where the notes of a slide begin.
const NOTES: &str = "Notes:";

/// A heading of the first or second level starts a slide, and so does a line
/// drawn between two.
pub(super) fn slides(blocks: &[Block]) -> Vec<Slide> {
    let mut slides = vec![Slide::default()];
    let mut in_notes = false;
    // How far the numbered list of each level has counted.
    let mut counted: [Option<u32>; 9] = [None; 9];
    for block in blocks {
        let number = match block {
            Block::Item(item) => {
                counted[item.level + 1..].fill(None);
                let last = counted[item.level];
                counted[item.level] =
                    (item.number).map(|first| last.map_or(first, |last| last.saturating_add(1)));
                counted[item.level]
            }
            _ => {
                counted = [None; 9];
                None
            }
        };
        if matches!(block, Block::Heading(1 | 2, _) | Block::Rule) {
            in_notes = false;
            if slides.last().is_some_and(|slide| !slide.is_empty()) {
                slides.push(Slide::default());
            }
            if let (Block::Heading(_, spans), Some(slide)) = (block, slides.last_mut()) {
                slide.title = spans.clone();
            }
            continue;
        }
        let Some(slide) = slides.last_mut() else {
            continue;
        };
        if let Block::Paragraph(spans) = block
            && let Some(rest) = words(spans).trim_start().strip_prefix(NOTES)
        {
            in_notes = true;
            slide.notes.extend(lines(rest));
            continue;
        }
        if in_notes {
            slide.notes.extend(note(block, number));
        } else {
            slide.pieces.extend(pieces(block, number));
        }
    }
    slides.retain(|slide| !slide.is_empty());
    slides
}

fn lines(text: &str) -> Vec<String> {
    let lines = text.trim().lines();
    lines.map(|line| line.trim_end().to_owned()).collect()
}

/// A block as it is read aloud.
fn note(block: &Block, number: Option<u32>) -> Vec<String> {
    match block {
        Block::Heading(_, spans) | Block::Paragraph(spans) | Block::Quote(spans) => {
            lines(&words(spans))
        }
        Block::Item(item) => {
            let mark = number.map_or("-".to_owned(), |number| format!("{number}."));
            let room = "  ".repeat(item.level);
            vec![format!("{room}{mark} {}", words(&item.spans))]
        }
        Block::Code(code) => code.clone(),
        Block::Table(rows, _) => rows
            .iter()
            .map(|row| {
                let cells: Vec<String> = row.iter().map(|cell| words(cell)).collect();
                cells.join(" | ")
            })
            .collect(),
        Block::Rule => Vec::new(),
    }
}

fn pieces(block: &Block, number: Option<u32>) -> Vec<Piece> {
    let line = |spans: &[Span], kind| {
        vec![Piece::Line(Line {
            spans: spans.to_vec(),
            kind,
        })]
    };
    match block {
        Block::Heading(_, spans) => line(spans, Mark::Strong),
        Block::Paragraph(spans) => line(spans, Mark::None),
        Block::Quote(spans) => line(spans, Mark::Quote),
        Block::Item(item) => {
            let kind = number.map_or(Mark::Bullet(item.level), |number| {
                Mark::Number(item.level, number)
            });
            line(&item.spans, kind)
        }
        Block::Code(code) => code
            .iter()
            .flat_map(|text| line(&[Span::plain(text)], Mark::Code))
            .collect(),
        Block::Table(rows, named) => vec![Piece::Table(rows.clone(), *named)],
        Block::Rule => Vec::new(),
    }
}
