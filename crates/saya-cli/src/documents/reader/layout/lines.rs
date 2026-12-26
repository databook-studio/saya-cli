//! Glyphs into lines.

use super::Glyph;

/// How many lines back a piece looks for the line it goes on with.
const PIECES_BACK: usize = 400;

/// Glyphs on one baseline.
pub(super) struct Line {
    pub glyphs: Vec<Glyph>,
    pub y: f32,
    pub x0: f32,
    pub x1: f32,
    pub size: f32,
}

impl Line {
    pub(super) fn new(glyph: Glyph) -> Self {
        Self {
            y: glyph.y,
            x0: glyph.x,
            x1: glyph.end,
            size: glyph.size,
            glyphs: vec![glyph],
        }
    }

    pub(super) fn of(glyphs: Vec<Glyph>) -> Option<Self> {
        let mut glyphs = glyphs.into_iter();
        let mut line = Self::new(glyphs.next()?);
        glyphs.for_each(|glyph| line.push(glyph));
        Some(line)
    }

    fn push(&mut self, glyph: Glyph) {
        if glyph.size > self.size * 1.15 {
            self.y = glyph.y;
            self.size = glyph.size;
        }
        self.x0 = self.x0.min(glyph.x);
        self.x1 = self.x1.max(glyph.end);
        self.glyphs.push(glyph);
    }

    fn append(&mut self, other: Self) {
        for glyph in other.glyphs {
            self.push(glyph);
        }
    }

    /// Whether the glyph goes on where this line stopped: on its baseline, or
    /// a raised or lowered figure right after its last glyph.
    fn takes(&self, glyph: &Glyph) -> bool {
        let big = self.size.max(glyph.size);
        let off = (self.y - glyph.y).abs();
        let gap = self.glyphs.last().map_or(0.0, |last| glyph.x - last.end);
        off <= 0.12 * big || (off <= 0.55 * big && gap > -0.3 * big && gap < 0.6 * big)
    }
}

/// Consecutive glyphs that stay on one baseline.
pub(super) fn drawn(glyphs: Vec<Glyph>) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for glyph in glyphs {
        match lines.last_mut() {
            Some(line) if line.takes(&glyph) => line.push(glyph),
            _ => lines.push(Line::new(glyph)),
        }
    }
    lines
}

/// Joins the pieces of one line that were drawn at different moments: the same
/// baseline, next to each other.
pub(super) fn join_pieces(lines: &mut Vec<Line>) {
    let mut kept: Vec<Line> = Vec::with_capacity(lines.len());
    for line in lines.drain(..) {
        let from = kept.len().saturating_sub(PIECES_BACK);
        let home = kept[from..].iter().rposition(|before| {
            let size = before.size.max(line.size);
            let gap = if line.x0 >= before.x1 - 0.2 * size {
                line.x0 - before.x1
            } else {
                before.x0 - line.x1
            };
            (before.y - line.y).abs() <= 0.12 * size && gap > -0.3 * size && gap < 1.2 * size
        });
        match home {
            Some(at) => kept[from + at].append(line),
            None => kept.push(line),
        }
    }
    *lines = kept;
}

/// Puts what is drawn over the page beside the line it stands on.
pub(super) fn add_over(lines: &mut Vec<Line>, over: Vec<Glyph>) {
    for piece in drawn(over) {
        let home = lines.iter_mut().find(|line| {
            (line.y - piece.y).abs() < 0.6 * line.size.max(piece.size)
                && (piece.x0 >= line.x1 - 1.0 || piece.x1 <= line.x0 + 1.0)
        });
        match home {
            Some(line) => line.append(piece),
            None => lines.push(piece),
        }
    }
}

/// Glyphs drawn in no order at all: many lines go back up over the line before.
pub(super) fn chaotic(lines: &[Line]) -> bool {
    let back_up = lines
        .windows(2)
        .filter(|pair| {
            let (before, after) = (&pair[0], &pair[1]);
            after.y > before.y + 0.5 * before.size && after.x0 < before.x1 && after.x1 > before.x0
        })
        .count();
    lines.len() > 8 && back_up * 3 > lines.len()
}

/// Lines ordered by height, with those at one height joined.
pub(super) fn rows(lines: Vec<Line>) -> Vec<Line> {
    let mut rows: Vec<Line> = Vec::new();
    for line in lines {
        match rows.last_mut() {
            Some(row) if (row.y - line.y).abs() <= 0.35 * row.size.max(line.size) => {
                row.append(line);
            }
            _ => rows.push(line),
        }
    }
    rows
}
