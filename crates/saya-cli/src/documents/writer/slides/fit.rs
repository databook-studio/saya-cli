//! How large the letters of a slide can be, and where one that holds too much
//! goes on to another. The sizes are reckoned, not measured: a program draws
//! the letters, and this side has no font.

use unicode_width::UnicodeWidthStr as _;

use super::super::columns::{self, Rows};
use super::super::spans::{Span, words};
use super::content::{Line, Mark, Piece};
use super::template::{BODY, POINT};

/// The sizes tried, in points, the largest first. The smallest are for tables:
/// text goes on to another slide before it gets so small.
const SIZES: [usize; 6] = [24, 20, 18, 16, 14, 12];
const SMALLEST_TEXT: usize = 16;
const TABLE: usize = 14;
/// The room a cell keeps free beside its words.
const CELL: usize = 16;
/// The room for text, in points, a little kept free.
const WIDTH: usize = BODY.width / POINT - 20;
const HEIGHT: usize = BODY.height / POINT - 10;
/// How far each level of a list is moved in, in points.
const STEP: usize = 36;

/// What stands on one page and the size of its letters.
#[derive(Debug)]
pub(super) struct Page {
    pub size: usize,
    pub pieces: Vec<Piece>,
}

pub(super) fn pages(pieces: Vec<Piece>) -> Vec<Page> {
    let table = pieces.iter().any(|piece| matches!(piece, Piece::Table(..)));
    let whole = |size: usize| {
        pieces.iter().all(|piece| match piece {
            Piece::Table(rows, _) => columns::whole(rows, WIDTH, size, CELL).is_some(),
            Piece::Line(_) => true,
        })
    };
    let tried = SIZES
        .into_iter()
        .filter(|size| table || *size >= SMALLEST_TEXT);
    for size in tried {
        if whole(size) && tall(&pieces, size) <= HEIGHT {
            return vec![Page { size, pieces }];
        }
    }
    let size = match table {
        true if whole(TABLE) => TABLE,
        true => SIZES[SIZES.len() - 1],
        false => SMALLEST_TEXT,
    };
    // Text is shared out evenly: no slide is left with one last point.
    let all = tall(&pieces, size);
    let share = if table {
        HEIGHT
    } else {
        all.div_ceil(all.div_ceil(HEIGHT))
    };
    let mut pages: Vec<Vec<Piece>> = vec![Vec::new()];
    let mut used = 0;
    let parts = pieces.into_iter().flat_map(|piece| match piece {
        Piece::Line(line) => cut(line, size).into_iter().map(Piece::Line).collect(),
        Piece::Table(rows, named) => cut_table(rows, named, size),
    });
    for piece in parts {
        let tall = height(&piece, size);
        if used > 0 && (used + tall > HEIGHT || used >= share) {
            pages.push(Vec::new());
            used = 0;
        }
        used += tall;
        if let Some(page) = pages.last_mut() {
            page.push(piece);
        }
    }
    // Shared out, it may have room for larger letters.
    let larger = SIZES.into_iter().take_while(|_| !table);
    let size = larger
        .filter(|larger| pages.iter().all(|page| tall(page, *larger) <= HEIGHT))
        .max()
        .unwrap_or(size);
    pages
        .into_iter()
        .map(|pieces| Page { size, pieces })
        .collect()
}

fn tall(pieces: &[Piece], size: usize) -> usize {
    pieces.iter().map(|piece| height(piece, size)).sum()
}

/// How many lines words take in a width, both in points.
fn lines(spans: &[Span], width: usize, size: usize) -> usize {
    // A letter is about half as wide as it is tall.
    let fit = (2 * width / size).max(1);
    let text = words(spans);
    let lines = text
        .split('\n')
        .map(|line| line.width().div_ceil(fit).max(1));
    lines.sum()
}

fn room(kind: Mark) -> usize {
    match kind {
        Mark::Bullet(level) | Mark::Number(level, _) => WIDTH.saturating_sub(STEP * (level + 1)),
        Mark::Quote => WIDTH - STEP,
        // Its letters are all as wide as the widest.
        Mark::Code => WIDTH * 4 / 5,
        Mark::None | Mark::Strong => WIDTH,
    }
}

pub(super) fn height(piece: &Piece, size: usize) -> usize {
    match piece {
        Piece::Line(line) => {
            lines(&line.spans, room(line.kind).max(100), size) * size * 6 / 5 + size / 3
        }
        Piece::Table(rows, _) => {
            let widths = widths(rows, size);
            let rows = rows.iter().map(|row| row_height(row, &widths, size));
            rows.sum::<usize>() + size
        }
    }
}

/// The width of each column of a table on a slide, in points.
pub(super) fn widths(rows: &Rows, size: usize) -> Vec<usize> {
    columns::broken(rows, WIDTH + 20, size, CELL)
}

pub(super) fn row_height(row: &[Vec<Span>], widths: &[usize], size: usize) -> usize {
    let cells = row.iter().zip(widths);
    let tallest =
        cells.map(|(cell, width)| lines(cell, width.saturating_sub(CELL).max(size), size));
    tallest.max().unwrap_or(1) * size * 6 / 5 + 8
}

/// A line that alone is taller than a slide, cut between words.
fn cut(line: Line, size: usize) -> Vec<Line> {
    let most = (HEIGHT / (size * 6 / 5)).saturating_sub(2).max(1);
    if lines(&line.spans, room(line.kind), size) <= most {
        return vec![line];
    }
    let fit = most * (2 * room(line.kind) / size).max(1) * 4 / 5;
    let mut cut = vec![Vec::new()];
    let mut used = 0;
    for span in line.spans {
        for word in span.text.split_inclusive([' ', '\n']) {
            for part in chunks(word, fit) {
                let wide = part.width();
                if used + wide > fit && used > 0 {
                    cut.push(Vec::new());
                    used = 0;
                }
                used += wide;
                if let Some(piece) = cut.last_mut() {
                    piece.push(Span {
                        text: part.to_owned(),
                        ..span.clone()
                    });
                }
            }
        }
    }
    cut.into_iter()
        .enumerate()
        .map(|(at, spans)| Line {
            spans,
            // It goes on: it is not another entry of the list.
            kind: if at == 0 { line.kind } else { Mark::None },
        })
        .collect()
}

/// A word that no line could hold, in parts.
fn chunks(word: &str, most: usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = word;
    while let Some((at, _)) = rest.char_indices().nth(most.max(1)) {
        parts.push(&rest[..at]);
        rest = &rest[at..];
    }
    parts.push(rest);
    parts
}

/// A table taller than a slide, in tables that each name the columns.
fn cut_table(rows: Vec<Vec<Vec<Span>>>, named: bool, size: usize) -> Vec<Piece> {
    let widths = widths(&rows, size);
    let whole = Piece::Table(rows, named);
    if height(&whole, size) <= HEIGHT {
        return vec![whole];
    }
    let Piece::Table(rows, _) = whole else {
        return Vec::new();
    };
    let head = if named { rows.first().cloned() } else { None };
    let mut tables: Vec<Vec<Vec<Vec<Span>>>> = vec![Vec::new()];
    let mut used = size;
    for row in rows {
        let tall = row_height(&row, &widths, size);
        if used + tall > HEIGHT && tables.last().is_some_and(|table| table.len() > 1) {
            tables.push(head.clone().into_iter().collect());
            used = size
                + head
                    .as_ref()
                    .map_or(0, |head| row_height(head, &widths, size));
        }
        used += tall;
        if let Some(table) = tables.last_mut() {
            table.push(row);
        }
    }
    let tables = tables.into_iter();
    tables.map(|rows| Piece::Table(rows, named)).collect()
}
