//! Text as a PDF writes it down, and as it is given on.

/// The letters of a glyph without what a page cannot show, or `None` when they
/// are none: a control character, or a code of the font's own.
pub(super) fn readable(text: &str) -> Option<String> {
    let nameless = |c: char| {
        c == '\u{fffd}'
            || (c.is_control() && !c.is_whitespace())
            || ('\u{e000}'..='\u{f8ff}').contains(&c)
    };
    if text.is_empty() || text.chars().any(nameless) {
        return None;
    }
    let mut kept = String::with_capacity(text.len());
    for c in text.chars().filter(|c| !hidden(*c)) {
        match c {
            c if c.is_whitespace() => kept.push(' '),
            // Letters drawn as one, given back as the letters they are.
            '\u{fb00}' => kept.push_str("ff"),
            '\u{fb01}' => kept.push_str("fi"),
            '\u{fb02}' => kept.push_str("fl"),
            '\u{fb03}' => kept.push_str("ffi"),
            '\u{fb04}' => kept.push_str("ffl"),
            '\u{fb05}' | '\u{fb06}' => kept.push_str("st"),
            c => kept.push(c),
        }
    }
    Some(kept)
}

/// Characters that turn the direction of a line or take no room.
fn hidden(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}'
        | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

/// A string of the file's own, in one of the ways the format allows.
pub(super) fn text_string(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| unit(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => bytes.iter().map(|byte| char::from(*byte)).collect(),
    }
}
