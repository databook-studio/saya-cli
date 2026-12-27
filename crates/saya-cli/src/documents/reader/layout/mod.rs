//! Glyphs to text. Lines keep the order the file draws them in when that order
//! runs down the page; otherwise they are ordered by position, columns apart.
//! Nothing here knows which format the glyphs came from.

mod blocks;
mod columns;
mod direction;
mod figures;
mod indic;
pub(super) mod letters;
mod lines;
pub(super) mod script;
mod write;

use lines::Line;

/// One glyph where it stands, in the direction its own line runs.
#[derive(Debug, Clone)]
pub(super) struct Glyph {
    pub x: f32,
    pub y: f32,
    pub end: f32,
    pub size: f32,
    /// The direction of the line, in steps of five degrees.
    pub angle: i32,
    /// Drawn over the page and not part of it: a form field's value.
    pub over: bool,
    pub text: String,
}

/// The text of one page.
pub(super) fn text(glyphs: &[Glyph]) -> String {
    let mut out = String::new();
    for angle in angles(glyphs) {
        let (over, body): (Vec<Glyph>, Vec<Glyph>) = glyphs
            .iter()
            .filter(|glyph| glyph.angle == angle)
            .cloned()
            .partition(|glyph| glyph.over);
        let mut found = lines::drawn(body);
        lines::join_pieces(&mut found);
        lines::add_over(&mut found, over);
        let right_to_left = reads_right_to_left(&found);
        let found = if lines::chaotic(&found) {
            let mut found = found;
            found.sort_by(|a, b| b.y.total_cmp(&a.y));
            lines::rows(found)
        } else {
            blocks::ordered(found)
        };
        for line in columns::ordered(found) {
            write::line(line, right_to_left, &mut out);
        }
    }
    out
}

/// The directions text runs in on this page, the most used first.
fn angles(glyphs: &[Glyph]) -> Vec<i32> {
    let mut counted: Vec<(i32, usize)> = Vec::new();
    for glyph in glyphs {
        match counted.iter_mut().find(|entry| entry.0 == glyph.angle) {
            Some(entry) => entry.1 += 1,
            None => counted.push((glyph.angle, 1)),
        }
    }
    counted.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    counted.into_iter().map(|entry| entry.0).collect()
}

fn reads_right_to_left(lines: &[Line]) -> bool {
    let count = |wanted: fn(char) -> bool| {
        lines
            .iter()
            .flat_map(|line| &line.glyphs)
            .filter(|glyph| glyph.text.chars().any(wanted))
            .count()
    };
    count(script::right_to_left) > count(|c| c.is_alphabetic() && !script::right_to_left(c))
}

#[cfg(test)]
mod figures_tests;
#[cfg(test)]
mod letters_tests;
#[cfg(test)]
mod tests;
