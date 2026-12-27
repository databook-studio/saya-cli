//! The numbers and marks of lists. They are not in the text: a program counts
//! them, and "as 4.2 says" means nothing without them.

use std::collections::HashMap;

use super::super::xml::{Bad, Token, Xml};
use super::properties::List;

const LEVELS: usize = 9;

#[derive(Debug, Clone, Default)]
struct Level {
    format: String,
    /// Such as `%1.%2)`.
    text: String,
    start: u32,
}

#[derive(Debug, Default)]
struct Scheme {
    levels: [Level; LEVELS],
}

#[derive(Debug, Default)]
struct Used {
    scheme: u32,
    /// The levels that begin at another number here.
    starts: [Option<u32>; LEVELS],
}

#[derive(Debug, Default)]
pub(super) struct Numbering {
    schemes: HashMap<u32, Scheme>,
    lists: HashMap<u32, Used>,
    /// How far each scheme has counted. Lists of one scheme count together.
    counted: HashMap<u32, [Option<u32>; LEVELS]>,
    begun: std::collections::HashSet<u32>,
}

impl Numbering {
    pub(super) fn read(mut xml: Xml<'_>) -> Result<Self, Bad> {
        let mut read = Self::default();
        let mut scheme: Option<u32> = None;
        let mut list: Option<u32> = None;
        let mut level = 0;
        loop {
            match xml.next()? {
                Token::Open(tag) => {
                    let value = || tag.get("val").unwrap_or_default();
                    match tag.name() {
                        "abstractNum" => {
                            scheme = tag.number("abstractNumId");
                            read.schemes
                                .insert(scheme.unwrap_or_default(), Scheme::default());
                        }
                        "num" => {
                            list = tag.number("numId");
                            read.lists.insert(list.unwrap_or_default(), Used::default());
                        }
                        "lvl" | "lvlOverride" => {
                            level = tag.number::<usize>("ilvl").unwrap_or(0).min(LEVELS - 1);
                        }
                        "abstractNumId" => {
                            if let Some(used) = list.and_then(|list| read.lists.get_mut(&list)) {
                                used.scheme = value().parse().unwrap_or_default();
                            }
                        }
                        "startOverride" => {
                            if let Some(used) = list.and_then(|list| read.lists.get_mut(&list)) {
                                used.starts[level] = tag.number("val");
                            }
                        }
                        name => {
                            let known = scheme.filter(|_| list.is_none());
                            let known = known.and_then(|scheme| read.schemes.get_mut(&scheme));
                            if let Some(scheme) = known {
                                match name {
                                    "numFmt" => scheme.levels[level].format = value(),
                                    "lvlText" => scheme.levels[level].text = value(),
                                    "start" => {
                                        scheme.levels[level].start = tag.number("val").unwrap_or(1);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                Token::Close(tag) => match tag.name() {
                    "abstractNum" => scheme = None,
                    "num" => list = None,
                    _ => {}
                },
                Token::End => return Ok(read),
                _ => {}
            }
        }
    }

    /// The mark of the next entry of a list, with the room before it, or
    /// nothing when the paragraph is in none.
    pub(super) fn mark(&mut self, list: List) -> Option<String> {
        let number = list.number.filter(|number| *number != 0)?;
        let at = list.level.unwrap_or(0).min(LEVELS - 1);
        let room = "  ".repeat(at);
        let used = self.lists.get(&number)?;
        let scheme = self.schemes.get(&used.scheme)?;
        let counted = self.counted.entry(used.scheme).or_default();
        if self.begun.insert(number) {
            for (level, start) in used.starts.iter().enumerate() {
                if start.is_some() {
                    counted[level] = None;
                }
            }
        }
        let start = |level: usize| used.starts[level].unwrap_or(scheme.levels[level].start);
        counted[at] = Some(counted[at].map_or(start(at), |last| last.saturating_add(1)));
        for below in &mut counted[at + 1..] {
            *below = None;
        }
        let level = &scheme.levels[at];
        if matches!(level.format.as_str(), "bullet" | "none") || !level.text.contains('%') {
            // A mark is a letter of a picture font more often than not.
            let words = level.text.trim();
            let said = level.format != "bullet" && !words.is_empty();
            return Some(if said {
                format!("{room}{words} ")
            } else if level.format == "none" {
                room
            } else {
                format!("{room}- ")
            });
        }
        let mut text = level.text.clone();
        for (above, format) in scheme.levels.iter().enumerate().take(at + 1) {
            let value = counted[above].unwrap_or(start(above));
            text = text.replace(&format!("%{}", above + 1), &counting(value, &format.format));
        }
        Some(format!("{room}{} ", text.trim()))
    }
}

fn counting(value: u32, format: &str) -> String {
    match format {
        "lowerLetter" => letters(value).to_lowercase(),
        "upperLetter" => letters(value),
        "lowerRoman" => roman(value).to_lowercase(),
        "upperRoman" => roman(value),
        "decimalZero" => format!("{value:02}"),
        _ => value.to_string(),
    }
}

/// A, B, .. Z, AA, BB: the letter is said again, as Word does.
fn letters(value: u32) -> String {
    let Some(at) = value.checked_sub(1) else {
        return value.to_string();
    };
    let letter = char::from(b'A' + u8::try_from(at % 26).unwrap_or(0));
    let times = (at / 26 + 1).min(10) as usize;
    std::iter::repeat_n(letter, times).collect()
}

fn roman(mut value: u32) -> String {
    const SIGNS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    if value == 0 || value > 4_999 {
        return value.to_string();
    }
    let mut text = String::new();
    for (worth, sign) in SIGNS {
        while value >= worth {
            text.push_str(sign);
            value -= worth;
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_the_list_asks() {
        assert_eq!(counting(28, "upperLetter"), "BB");
        assert_eq!(counting(1994, "lowerRoman"), "mcmxciv");
        assert_eq!(counting(0, "upperRoman"), "0");
        assert_eq!(counting(7, "decimalZero"), "07");
        assert_eq!(counting(7, "chineseCounting"), "7");
    }
}
