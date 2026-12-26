//! Right-to-left text: a page shows it from its end, and the text wants it
//! from its start. Numbers and Latin words inside it keep their own order.

use super::figures::{self, Before, joins_number};
use super::script::{digit, hebrew, right_to_left};
use super::write::Cluster;

/// A gap wider than this part of the letter size parts two cells of a table.
const CELL_GAP: f32 = 1.0;

#[derive(Debug, PartialEq, Clone, Copy)]
enum Kind {
    Right,
    Left,
    Number,
    Other,
}

fn kind(text: &str) -> Kind {
    if joins_number(text) {
        Kind::Other
    } else if text.chars().any(right_to_left) {
        Kind::Right
    } else if text.chars().any(digit) {
        Kind::Number
    } else if text.chars().any(char::is_alphabetic) {
        Kind::Left
    } else {
        Kind::Other
    }
}

/// The text of one line, given from left to right, in reading order. The cells
/// of a table row follow the direction of the line, each read by itself.
pub(super) fn reading_order(
    clusters: Vec<Cluster>,
    size: f32,
    page_reads_right_to_left: bool,
) -> String {
    let count = |wanted: Kind| clusters.iter().filter(|c| kind(&c.text) == wanted).count();
    let (right, left) = (count(Kind::Right), count(Kind::Left));
    let numbers_only = left == 0 && right == 0 && count(Kind::Number) > 0;
    if right == 0 && !(numbers_only && page_reads_right_to_left) {
        return clusters.into_iter().map(|c| c.text).collect();
    }
    let letters = || clusters.iter().flat_map(|c| c.text.chars());
    let before = if right > 0 && letters().filter(|c| right_to_left(*c)).all(hebrew) {
        Before::Other
    } else {
        Before::Unknown
    };
    let turned = right >= left || page_reads_right_to_left;
    let mut cells = cells(clusters, size);
    if turned {
        cells.reverse();
    }
    for (at, cell) in cells.iter_mut().enumerate() {
        let figure = figures::alone(cell);
        if !turned {
            turn_right(cell, before);
        } else if figure || !numbers_only {
            cell.reverse();
            // The dash after a list's own number is no minus.
            if figure && (at > 0 || numbers_only) {
                figures::minus_first(cell);
            }
            turn_back_left(cell, before);
        }
    }
    let cells: Vec<String> = cells.into_iter().map(|cell| cell.concat()).collect();
    cells.join(" ")
}

/// Splits a line where a gap is too wide to be a space between words.
fn cells(clusters: Vec<Cluster>, size: f32) -> Vec<Vec<String>> {
    let mut cells = vec![Vec::new()];
    let mut end = f32::MAX;
    for cluster in clusters {
        if !cluster.text.trim().is_empty() {
            if cluster.x - end > CELL_GAP * size {
                cells.push(Vec::new());
            }
            end = if end == f32::MAX {
                cluster.end
            } else {
                end.max(cluster.end)
            };
        }
        if let Some(cell) = cells.last_mut() {
            cell.push(cluster.text);
        }
    }
    let blank = |text: &String| text.trim().is_empty();
    if cells.len() > 1 {
        for cell in &mut cells {
            while cell.last().is_some_and(blank) {
                cell.pop();
            }
        }
    }
    cells
}

/// In a reversed line, turns the left-to-right runs back.
fn turn_back_left(text: &mut [String], mut before: Before) {
    let kinds: Vec<Kind> = text.iter().map(|text| kind(text)).collect();
    let mut at = 0;
    while at < text.len() {
        // A full stop right of a Latin word on the page belongs to that word.
        let closes_word = matches!(text[at].as_str(), "." | "," | "!" | "?")
            && (at == 0 || text[at - 1].trim().is_empty())
            && kinds.get(at + 1) == Some(&Kind::Left);
        let signs = figures::signs_before(&text[at..], before);
        if !closes_word && signs == 0 && !matches!(kinds[at], Kind::Left | Kind::Number) {
            before = before.after(&text[at]);
            mirror(&mut text[at]);
            at += 1;
            continue;
        }
        let first = kinds[at + signs];
        let mut last = at + signs;
        for (next, kind) in kinds.iter().enumerate().skip(at + signs) {
            match kind {
                Kind::Right => break,
                Kind::Left | Kind::Number => {
                    if next - last > 2 && first == Kind::Number {
                        break;
                    }
                    last = next;
                }
                Kind::Other => {}
            }
        }
        if kinds[last] == Kind::Number {
            last += figures::signs_after(&text[last], &text[last + 1..], before);
        }
        for text in &text[at..=last] {
            before = before.after(text);
        }
        text[at..=last].reverse();
        at = last + 1;
    }
}

/// In a line that reads from the left, turns the right-to-left runs.
fn turn_right(text: &mut [String], before: Before) {
    let kinds: Vec<Kind> = text.iter().map(|text| kind(text)).collect();
    let mut at = 0;
    while at < text.len() {
        if kinds[at] != Kind::Right {
            at += 1;
            continue;
        }
        let run = kinds[at..].iter().take_while(|kind| **kind != Kind::Left);
        let last = run
            .enumerate()
            .filter(|(_, kind)| **kind == Kind::Right)
            .last()
            .map_or(at, |(offset, _)| at + offset);
        text[at..=last].reverse();
        turn_back_left(&mut text[at..=last], before);
        at = last + 1;
    }
}

/// Brackets are named by what they do, not by how they look.
fn mirror(text: &mut String) {
    let other = match text.as_str() {
        "(" => ")",
        ")" => "(",
        "[" => "]",
        "]" => "[",
        "«" => "»",
        "»" => "«",
        _ => return,
    };
    *text = other.to_owned();
}
