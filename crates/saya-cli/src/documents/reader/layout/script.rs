//! What the layout must know about single letters.

pub(in super::super) fn right_to_left(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}'
        | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
        && !digit(c)
}

/// Right-to-left letters that are not of the Arabic family.
pub(super) fn hebrew(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{5ff}' | '\u{7c0}'..='\u{85f}' | '\u{fb1d}'..='\u{fb4f}'
        | '\u{10800}'..='\u{10cff}' | '\u{1e800}'..='\u{1ebff}')
}

/// A page with fewer right-to-left letters than this cannot be out of order.
const FEW_LETTERS: usize = 5;
/// More letters in a row than one word has.
const LONG_WORD: usize = 20;

/// Whether the text holds more right-to-left letters than one foreign word.
pub(in super::super) fn runs_right_to_left(text: &str) -> bool {
    let counts = text
        .split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|c| c.is_alphabetic() && right_to_left(*c))
                .count()
        })
        .filter(|letters| *letters > 0);
    let (words, letters) = counts.fold((0, 0), |(words, all), more| (words + 1, all + more));
    letters > LONG_WORD || (words > 1 && letters >= FEW_LETTERS)
}

pub(super) fn digit(c: char) -> bool {
    // The Arabic signs for decimals and thousands are part of their number.
    c.is_ascii_digit()
        || matches!(c, '\u{660}'..='\u{669}' | '\u{66b}' | '\u{66c}' | '\u{6f0}'..='\u{6f9}')
}

/// Marks that sit on the letter before them.
pub(super) fn mark(c: char) -> bool {
    matches!(c,
        '\u{300}'..='\u{36f}'
        // Hebrew points and Arabic vowel signs.
        | '\u{591}'..='\u{5bd}' | '\u{5bf}' | '\u{5c1}' | '\u{5c2}' | '\u{5c4}' | '\u{5c5}'
        | '\u{5c7}' | '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}'
        | '\u{6d6}'..='\u{6dc}'
        // Thai.
        | '\u{e31}' | '\u{e34}'..='\u{e3a}' | '\u{e47}'..='\u{e4e}'
        // Devanagari.
        | '\u{901}'..='\u{903}' | '\u{93c}' | '\u{941}'..='\u{948}' | '\u{94d}')
}

/// Arabic letters that never join the one after them.
fn stands_alone(c: char) -> bool {
    matches!(c, '\u{621}'..='\u{625}' | '\u{627}' | '\u{629}' | '\u{62f}'..='\u{632}'
        | '\u{648}' | '\u{649}')
}

/// Arabic shapes that are joined to the letter before them.
fn joined_shape(c: char) -> bool {
    /// Letters with two shapes, alone and end; the others have four: alone,
    /// end, start, middle.
    const TWO_SHAPES: [u32; 16] = [
        0xfe81, 0xfe83, 0xfe85, 0xfe87, 0xfe8d, 0xfe93, 0xfea9, 0xfeab, 0xfead, 0xfeaf, 0xfeed,
        0xfeef, 0xfef5, 0xfef7, 0xfef9, 0xfefb,
    ];
    let c = c as u32;
    if !(0xfe81..=0xfefc).contains(&c) {
        return false;
    }
    for alone in TWO_SHAPES {
        if c == alone || c == alone + 1 {
            return c == alone + 1;
        }
    }
    let first = match c {
        0xfe89..=0xfe8c => 0xfe89,
        0xfe8f..=0xfe92 => 0xfe8f,
        0xfe95..=0xfea8 => 0xfe95,
        0xfeb1..=0xfeec => 0xfeb1,
        _ => 0xfef1,
    };
    (c - first) % 4 % 2 == 1
}

/// Pairs that cannot stand side by side: a letter that never joins the next
/// one, followed by a shape joined to the letter before it. The file's own
/// table names the first of them wrongly.
pub(in super::super) fn impossible_joins(text: &str) -> usize {
    text.chars()
        .zip(text.chars().skip(1))
        .filter(|&(before, after)| stands_alone(before) && joined_shape(after))
        .count()
}
