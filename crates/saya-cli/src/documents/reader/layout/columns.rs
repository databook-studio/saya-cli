//! Two columns whose lines were drawn across the page, row by row.

use super::Glyph;
use super::lines::Line;

/// Pages with more lines than this are not searched for a gutter.
const MOST_LINES: usize = 2_000;
/// The fewest rows that make two columns.
const FEWEST_ROWS: usize = 6;
/// The fewest glyphs a row of a column holds on average: less is a table.
const FEWEST_GLYPHS: usize = 25;

/// Whether nothing of the line stands at `x`.
fn clear(line: &Line, x: f32) -> bool {
    !line
        .glyphs
        .iter()
        .any(|glyph| glyph.x < x + 3.0 && glyph.end > x - 3.0 && !glyph.text.trim().is_empty())
}

/// Where the space between two columns stands, when the page has one.
fn gutter(lines: &[Line]) -> Option<f32> {
    if lines.len() > MOST_LINES {
        return None;
    }
    let low = lines.iter().map(|line| line.x0).fold(f32::MAX, f32::min);
    let high = lines.iter().map(|line| line.x1).fold(f32::MIN, f32::max);
    let crossing = |x: f32| lines.iter().filter(|line| !clear(line, x)).count();
    let is_column = |x: f32, left: bool| {
        let rows: Vec<usize> = lines
            .iter()
            .filter(|line| clear(line, x))
            .map(|line| line.glyphs.iter().filter(|g| (g.x < x) == left).count())
            .filter(|&glyphs| glyphs > 0)
            .collect();
        rows.len() >= FEWEST_ROWS && rows.iter().sum::<usize>() >= FEWEST_GLYPHS * rows.len()
    };
    (20..=80)
        .map(|percent| low + (high - low) * percent as f32 / 100.0)
        .filter(|&x| crossing(x) * 5 <= lines.len() && is_column(x, true) && is_column(x, false))
        .min_by_key(|&x| crossing(x))
}

/// Rows that hold two columns are read left, then right. A line across both
/// starts a new band.
pub(super) fn ordered(lines: Vec<Line>) -> Vec<Line> {
    let holds_both = |x: f32| {
        let both = |line: &&Line| line.x0 < x && line.x1 > x && clear(line, x);
        lines.iter().filter(both).count() >= FEWEST_ROWS
    };
    let Some(x) = gutter(&lines).filter(|&x| holds_both(x)) else {
        return lines;
    };
    let (mut out, mut left, mut right) = (Vec::new(), Vec::new(), Vec::new());
    for line in lines {
        if clear(&line, x) {
            let (a, b): (Vec<Glyph>, Vec<Glyph>) = line.glyphs.into_iter().partition(|g| g.x < x);
            left.extend(Line::of(a));
            right.extend(Line::of(b));
        } else {
            out.extend(ordered(std::mem::take(&mut left)));
            out.extend(ordered(std::mem::take(&mut right)));
            out.push(line);
        }
    }
    out.extend(ordered(left));
    out.extend(ordered(right));
    out
}
