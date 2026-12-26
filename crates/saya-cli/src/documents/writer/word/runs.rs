//! The words of a paragraph, each run with its look, and the links they hold.

use std::collections::HashMap;

use super::super::package::{Relations, escaped, from_right, right_to_left};
use super::super::spans::{Span, words};

#[derive(Default)]
pub(super) struct Runs {
    pub relations: Relations,
    /// The relation of each address, so that one is stated once.
    links: HashMap<String, String>,
}

impl Runs {
    /// One paragraph. `properties` come first in the order the format asks for.
    /// In a table, `cell` is the size of the letters and whether they head it.
    pub(super) fn paragraph(
        &mut self,
        properties: &str,
        spans: &[Span],
        cell: Option<(usize, bool)>,
    ) -> String {
        let text = words(spans);
        let bidi = if right_to_left(&text) {
            "<w:bidi/>"
        } else {
            ""
        };
        // The room before and after stands behind the direction in the format.
        let (before, after) = match properties.find("<w:spacing") {
            Some(at) => properties.split_at(at),
            None => (properties, ""),
        };
        let mut out = String::from("<w:p>");
        if !(properties.is_empty() && bidi.is_empty()) {
            out.push_str(&format!("<w:pPr>{before}{bidi}{after}</w:pPr>"));
        }
        for span in spans {
            let runs = run(span, cell);
            match &span.link {
                Some(address) => {
                    let id = self.link(address);
                    out.push_str(&format!("<w:hyperlink r:id=\"{id}\">{runs}</w:hyperlink>"));
                }
                None => out.push_str(&runs),
            }
        }
        out.push_str("</w:p>");
        out
    }

    fn link(&mut self, address: &str) -> String {
        if let Some(known) = self.links.get(address) {
            return known.clone();
        }
        let id = self.relations.link(address);
        self.links.insert(address.to_owned(), id.clone());
        id
    }
}

/// The runs of one span: one for each direction its letters are read in.
fn run(span: &Span, cell: Option<(usize, bool)>) -> String {
    let bold = cell.is_some_and(|(_, head)| head);
    let mut out = String::new();
    for (text, right) in directions(&span.text) {
        let mut look = String::new();
        if span.link.is_some() {
            look.push_str("<w:rStyle w:val=\"Hyperlink\"/>");
        }
        if span.look.code {
            look.push_str(
                "<w:rFonts w:ascii=\"Courier New\" w:hAnsi=\"Courier New\" w:cs=\"Courier New\"/>",
            );
        }
        // Each is stated a second time for letters read from the right.
        for (on, mark) in [(bold || span.look.bold, "b"), (span.look.slanted, "i")] {
            if on {
                look.push_str(&format!("<w:{mark}/><w:{mark}Cs/>"));
            }
        }
        if span.look.struck {
            look.push_str("<w:strike/>");
        }
        if let Some((size, _)) = cell {
            let halves = 2 * size;
            look.push_str(&format!(
                "<w:sz w:val=\"{halves}\"/><w:szCs w:val=\"{halves}\"/>"
            ));
        }
        if right {
            look.push_str("<w:rtl/>");
        }
        out.push_str("<w:r>");
        if !look.is_empty() {
            out.push_str(&format!("<w:rPr>{look}</w:rPr>"));
        }
        for (at, line) in text.split('\n').enumerate() {
            if at > 0 {
                out.push_str("<w:br/>");
            }
            for (at, piece) in line.split('\t').enumerate() {
                if at > 0 {
                    out.push_str("<w:tab/>");
                }
                if !piece.is_empty() {
                    let piece = escaped(piece);
                    out.push_str(&format!("<w:t xml:space=\"preserve\">{piece}</w:t>"));
                }
            }
        }
        out.push_str("</w:r>");
    }
    out
}

/// Text in pieces of one direction. What has none of its own, such as a space
/// or a sign, goes with the letters before it.
fn directions(text: &str) -> Vec<(&str, bool)> {
    let mut pieces = Vec::new();
    let (mut start, mut now) = (0, None);
    for (at, letter) in text.char_indices() {
        let right = from_right(letter);
        if !right && !letter.is_alphanumeric() {
            continue;
        }
        if now.is_some_and(|now| now != right) {
            pieces.push((&text[start..at], now == Some(true)));
            start = at;
        }
        now = Some(right);
    }
    if start < text.len() {
        pieces.push((&text[start..], now == Some(true)));
    }
    pieces
}
