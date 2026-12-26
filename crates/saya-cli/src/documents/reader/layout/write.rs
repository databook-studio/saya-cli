//! One line of glyphs as a line of text: spaces from gaps, marks on their
//! letters, and the letters in the order they are read.

use super::Glyph;
use super::lines::Line;
use super::script::{mark, right_to_left};
use super::{direction, indic};

/// A gap wider than this part of the letter size is a space between words.
const WORD_GAP: f32 = 0.13;

/// A letter with its marks. The text of a gap is a space.
pub(super) struct Cluster {
    pub end: f32,
    pub text: String,
    pub x: f32,
}

pub(super) fn line(line: Line, right_to_left: bool, out: &mut String) {
    let size = line.size;
    let mut glyphs = with_marks(line.glyphs);
    glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut clusters = clusters(glyphs);
    indic::vowels_after(&mut clusters);
    let text = direction::reading_order(clusters, size, right_to_left);
    if !text.trim().is_empty() {
        out.push_str(text.trim());
        out.push('\n');
    }
}

/// A mark belongs to the letter drawn just before it, when it stands on it.
fn with_marks(glyphs: Vec<Glyph>) -> Vec<Glyph> {
    let mut whole: Vec<Glyph> = Vec::with_capacity(glyphs.len());
    for glyph in glyphs {
        let is_mark =
            !glyph.text.is_empty() && glyph.text.chars().all(|c| mark(c) && !right_to_left(c));
        let letter = whole.last_mut().filter(|letter| {
            is_mark
                && !letter.text.trim().is_empty()
                && glyph.x > letter.x - 0.5 * glyph.size
                && glyph.x < letter.end + 0.3 * glyph.size
        });
        match letter {
            Some(letter) => {
                letter.text.push_str(&glyph.text);
                let reach = glyph.end.min(letter.end + 0.2 * glyph.size);
                letter.end = letter.end.max(reach);
            }
            None => whole.push(glyph),
        }
    }
    whole
}

/// Letter-spaced text has a gap after every letter, so a space is wider than
/// the usual gap of its line.
fn space_width(glyphs: &[Glyph]) -> f32 {
    let mut gaps: Vec<f32> = glyphs
        .windows(2)
        .filter(|pair| pair.iter().all(|glyph| !glyph.text.trim().is_empty()))
        .map(|pair| (pair[1].x - pair[0].end) / pair[1].size.max(0.1))
        .collect();
    gaps.sort_by(f32::total_cmp);
    let usual = if gaps.len() >= 8 {
        gaps[gaps.len() / 2].clamp(0.0, 0.5)
    } else {
        0.0
    };
    usual + WORD_GAP
}

fn clusters(glyphs: Vec<Glyph>) -> Vec<Cluster> {
    let space = space_width(&glyphs);
    let mut clusters: Vec<Cluster> = Vec::new();
    for glyph in glyphs {
        if let Some(last) = clusters.last_mut() {
            // Drawn twice in one place: how some writers make bold.
            if (glyph.x - last.x).abs() < 0.06 * glyph.size && last.text == glyph.text {
                continue;
            }
            if glyph.text.chars().all(mark)
                && !last.text.trim().is_empty()
                && glyph.x < last.end + 0.1 * glyph.size
            {
                last.text.push_str(&glyph.text);
                last.end = last.end.max(glyph.end);
                continue;
            }
            if glyph.x - last.end > space * glyph.size
                && !last.text.ends_with(' ')
                && !glyph.text.starts_with(' ')
            {
                let gap = Cluster {
                    x: last.end,
                    end: glyph.x,
                    text: " ".into(),
                };
                clusters.push(gap);
            }
        }
        if !indic::hook_before(&mut clusters, &glyph) {
            clusters.push(Cluster {
                x: glyph.x,
                end: glyph.end,
                text: glyph.text,
            });
        }
    }
    clusters
}
