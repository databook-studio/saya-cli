//! Keeping the user's yes or no: where their sentences end, and whether one of
//! them says no. The list of negations is English only; a no in another
//! language is not seen.

use super::wording;

/// Negations, as [`wording::tokens`] spells them, apostrophes dropped.
const NEGATIONS: &[&str] = &[
    "never", "not", "no", "nor", "cannot", "cant", "dont", "doesnt", "didnt", "wont", "shouldnt",
    "mustnt", "isnt", "arent", "avoid", "avoids", "avoiding", "stop", "stops", "stopping",
    "without",
];

pub(super) fn negates(text: &str) -> bool {
    let words = wording::tokens(text);
    words.iter().any(|word| NEGATIONS.contains(&word.as_str()))
        || words.windows(2).any(|pair| pair == ["instead", "of"])
}

/// What was typed, lowercased with every run of whitespace one space, and the
/// places in it where a sentence or line ends.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Sentences {
    pub(super) words: String,
    ends: Vec<usize>,
}

impl Sentences {
    /// At most `bound` bytes of `text`.
    pub(super) fn of(text: &str, bound: usize) -> Self {
        let mut read = Self::default();
        let mut spaced = false;
        let mut chars = text.chars().flat_map(char::to_lowercase).peekable();
        while let Some(c) = chars.next() {
            if c.is_whitespace() {
                spaced = true;
                if c == '\n' {
                    read.ends.push(read.words.len());
                }
                continue;
            }
            if read.words.len() + c.len_utf8() + 1 > bound {
                break;
            }
            if spaced && !read.words.is_empty() {
                read.words.push(' ');
            }
            spaced = false;
            read.words.push(c);
            let ends = match c {
                '\u{3002}' | '\u{ff01}' | '\u{ff1f}' | '\u{ff1b}' => true,
                '.' | '!' | '?' | ';' => chars.peek().is_none_or(|next| next.is_whitespace()),
                _ => false,
            };
            if ends {
                read.ends.push(read.words.len());
            }
        }
        read
    }

    /// For each place `quote` stands, whether the sentences it sits in say no.
    pub(super) fn negated_at<'a>(&'a self, quote: &'a str) -> impl Iterator<Item = bool> + 'a {
        self.words.match_indices(quote).map(|(start, found)| {
            let end = start + found.len();
            let from = self.ends.iter().rev().find(|at| **at <= start);
            let to = self.ends.iter().find(|at| **at >= end);
            negates(&self.words[from.map_or(0, |at| *at)..to.map_or(self.words.len(), |at| *at)])
        })
    }
}
