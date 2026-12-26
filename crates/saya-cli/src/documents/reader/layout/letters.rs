//! Letters a file names by their shape, given back as the letters they are.
//!
//! An Arabic letter has up to four shapes, each with a character of its own. A
//! search and a model look for the letter. Some shapes belong to two letters,
//! one of Arabic and one of Persian or Urdu, and a font names only one: which
//! was meant is told by the other letters of the page, or of the document.

use std::collections::HashMap;
use std::sync::LazyLock;

/// The fewest letters only Arabic writes that make a text Arabic.
const FEWEST_SIGNS: usize = 2;
/// So many foreign letters tell the language without the rest of the document.
const SURE_SIGNS: usize = 10;
/// The letter Arabic and Persian share, and Urdu has beside a second one.
const HEH: char = '\u{647}';
/// An Arabic text may name a foreign thing: one foreign letter in this many.
const FOREIGN_ONE_IN: usize = 20;

static SHAPES: LazyLock<HashMap<char, String>> =
    LazyLock::new(|| table(include_str!("shapes.txt")));

fn table(source: &str) -> HashMap<char, String> {
    let letter = |code: &str| {
        u32::from_str_radix(code, 16)
            .ok()
            .and_then(char::from_u32)
            .unwrap_or(char::REPLACEMENT_CHARACTER)
    };
    let mut shapes = HashMap::new();
    for line in source.lines().filter(|line| !line.starts_with('#')) {
        let mut runs = line.split(' ');
        let mut at = runs.next().map_or(0, |first| u32::from(letter(first)));
        for run in runs {
            let (letters, times) = run.split_once('*').unwrap_or((run, "1"));
            let letters: String = letters.split('+').map(letter).collect();
            for _ in 0..times.parse().unwrap_or(1) {
                shapes.extend(char::from_u32(at).map(|shape| (shape, letters.clone())));
                at += 1;
            }
        }
    }
    shapes
}

/// Gives every page its letters in place of their shapes.
pub(in super::super) fn plain(pages: &mut [String]) {
    let signs: Vec<Signs> = pages.iter().map(|page| Signs::of(page)).collect();
    let whole = signs.iter().fold(Signs::default(), |all, page| Signs {
        arabic: all.arabic + page.arabic,
        foreign: all.foreign + page.foreign,
        not_persian: all.not_persian + page.not_persian,
    });
    for (page, signs) in pages.iter_mut().zip(signs) {
        let arabic = signs.is_arabic() || (signs.foreign == 0 && whole.is_arabic());
        let writing = if arabic {
            Writing::Arabic
        } else if signs.is_persian(&whole) {
            Writing::Persian
        } else {
            Writing::Unknown
        };
        *page = letters(page, writing);
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Writing {
    Arabic,
    Persian,
    Unknown,
}

fn letters(text: &str, writing: Writing) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_inclusive(char::is_whitespace) {
        // A foreign name in an Arabic text keeps its own letters.
        let arabic = writing == Writing::Arabic && !word.chars().any(foreign);
        let meant = |c| match shared(c) {
            // Persian has one heh, and it is the Arabic one.
            Some(HEH) if writing == Writing::Persian => Some(HEH),
            letter => letter.filter(|_| arabic),
        };
        for c in word.chars() {
            if let Some(letter) = meant(c) {
                out.push(letter);
            } else if let Some(letters) = SHAPES.get(&c) {
                out.push_str(letters);
            } else {
                out.push(c);
            }
        }
    }
    out
}

/// How many letters of a text tell which language writes them.
#[derive(Default)]
struct Signs {
    arabic: usize,
    foreign: usize,
    /// Those of the foreign letters that Persian does not write either.
    not_persian: usize,
}

impl Signs {
    fn of(text: &str) -> Self {
        let mut signs = Self::default();
        let mut letters = text.chars().peekable();
        while let Some(c) = letters.next() {
            let ends_word = !letters.peek().is_some_and(|next| next.is_alphabetic());
            signs.arabic += usize::from(only_arabic(c, ends_word));
            signs.foreign += usize::from(foreign(c));
            signs.not_persian += usize::from(foreign(c) && !persian(c));
        }
        signs
    }

    fn is_arabic(&self) -> bool {
        self.arabic >= FEWEST_SIGNS && self.foreign * FOREIGN_ONE_IN <= self.arabic
    }

    /// Whether the page is Persian. Every second letter that Urdu adds to
    /// Arabic is one Persian does not have, so many without one are enough;
    /// for few, the rest of the document must have none either.
    fn is_persian(&self, whole: &Self) -> bool {
        let sure = self.foreign >= SURE_SIGNS || whole.not_persian == 0;
        self.not_persian == 0 && whole.foreign > 0 && sure
    }
}

/// Persian writes these besides the Arabic letters: peh, tcheh, jeh, keheh, gaf,
/// its yeh, and heh with a yeh above.
fn persian(c: char) -> bool {
    matches!(c, '\u{67e}' | '\u{686}' | '\u{698}' | '\u{6a9}' | '\u{6af}' | '\u{6c0}' | '\u{6cc}'
        | '\u{fb56}'..='\u{fb59}' | '\u{fb7a}'..='\u{fb7d}' | '\u{fb8a}' | '\u{fb8b}'
        | '\u{fb8e}'..='\u{fb95}' | '\u{fba4}' | '\u{fba5}')
}

/// Letters Persian and Urdu do not write: teh marbuta, alef with a hamza below,
/// and yeh and kaf where they end a word and look different.
fn only_arabic(c: char, ends_word: bool) -> bool {
    match c {
        '\u{625}' | '\u{629}' | '\u{fe87}' | '\u{fe88}' | '\u{fe93}' | '\u{fe94}' => true,
        '\u{fed9}' | '\u{feda}' | '\u{fef1}' | '\u{fef2}' | '\u{fef9}' | '\u{fefa}' => true,
        '\u{643}' | '\u{64a}' => ends_word,
        _ => false,
    }
}

/// Letters Arabic does not write, such as peh, tcheh, jeh, gaf and keheh.
fn foreign(c: char) -> bool {
    let letter = matches!(c, '\u{672}'..='\u{6d3}' | '\u{750}'..='\u{77f}'
        | '\u{fb52}'..='\u{fbb1}' | '\u{fbd3}'..='\u{fbe7}');
    letter && shared(c).is_none()
}

/// The Arabic letter with this shape, for shapes and letters named after
/// keheh, the hehs of Urdu and the yeh of Persian.
fn shared(c: char) -> Option<char> {
    match c {
        '\u{fb90}' | '\u{fb91}' => Some('\u{643}'),
        '\u{6be}' | '\u{fba6}'..='\u{fbad}' => Some(HEH),
        // At the end of a word it has no dots: an alef maksura.
        '\u{fbfc}' | '\u{fbfd}' => Some('\u{649}'),
        '\u{fbfe}' | '\u{fbff}' => Some('\u{64a}'),
        _ => None,
    }
}
