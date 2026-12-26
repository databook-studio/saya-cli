//! One paragraph while its runs are read.

use super::properties::List;
use super::styles::Resolved;

/// The longest address written beside the words that lead to it.
const MAX_ADDRESS: usize = 2_000;

#[derive(Debug, Default)]
pub(super) struct Paragraph {
    pub text: String,
    pub style: Resolved,
    pub outline: Option<usize>,
    pub list: List,
    pub joined: bool,
    /// What goes below it: notes, remarks, the text of boxes.
    pub after: Vec<String>,
    /// The text now written is hidden in the program.
    hidden: bool,
    links: Vec<(usize, String)>,
}

impl Paragraph {
    /// Adds text. Hidden text is read like any other and is marked, so that
    /// nobody takes it for what the document shows.
    pub(super) fn push(&mut self, text: &str, hidden: bool) {
        if hidden != self.hidden {
            self.text.push_str(if hidden { "[hidden: " } else { "]" });
            self.hidden = hidden;
        }
        self.text.push_str(text);
    }

    pub(super) fn link(&mut self, address: Option<&str>) {
        let address = address.unwrap_or_default().trim();
        let cut = address.chars().take(MAX_ADDRESS).collect();
        self.links.push((self.text.len(), cut));
    }

    /// Ends the last link: its address follows its words, unless they are it.
    pub(super) fn end_link(&mut self) {
        let Some((start, address)) = self.links.pop() else {
            return;
        };
        let words = self.text.get(start..).unwrap_or_default().trim();
        let same = address.strip_prefix("mailto:").unwrap_or(&address);
        if !address.is_empty() && !words.is_empty() && !words.contains(same.trim_end_matches('/')) {
            self.text.push_str(&format!(" <{address}>"));
        }
    }

    /// The whole of it, with the mark a list gives it.
    pub(super) fn finish(&mut self, mark: Option<String>) -> String {
        while !self.links.is_empty() {
            self.end_link();
        }
        if self.hidden {
            self.text.push(']');
            self.hidden = false;
        }
        let text = self.text.trim_end();
        let text = if mark.is_some() {
            text.trim_start()
        } else {
            text
        };
        let mut whole = String::new();
        if !text.trim().is_empty() {
            if let Some(level) = self.outline.or(self.style.heading) {
                whole = format!("{} ", "#".repeat(level.min(6)));
                whole.push_str(mark.as_deref().unwrap_or_default().trim_start());
            } else {
                whole.push_str(mark.as_deref().unwrap_or_default());
            }
            whole.push_str(text);
        }
        for after in &self.after {
            if !whole.is_empty() {
                whole.push('\n');
            }
            whole.push_str(after);
        }
        whole
    }
}

/// A letter given by its number in a picture font: the few that forms and
/// lists use. The others have no name.
pub(super) fn symbol(font: &str, number: &str) -> Option<char> {
    let code = u32::from_str_radix(number, 16).ok()?;
    let low = if (0xF000..=0xF0FF).contains(&code) {
        code - 0xF000
    } else {
        code
    };
    match (font.to_lowercase().as_str(), low) {
        ("wingdings", 0xFC) => Some('✓'),
        ("wingdings", 0xFB) => Some('✗'),
        ("wingdings", 0xFE) => Some('☑'),
        ("wingdings", 0xFD | 0x78) => Some('☒'),
        ("wingdings", 0xA8 | 0x6F | 0x71) => Some('☐'),
        ("wingdings", 0xE0) => Some('→'),
        ("wingdings", 0xDF) => Some('←'),
        ("symbol" | "wingdings", 0xB7 | 0x6C | 0xA7) => Some('•'),
        ("symbol", 0xB0) => Some('°'),
        ("symbol", 0xB1) => Some('±'),
        ("symbol", 0xA3) => Some('≤'),
        ("symbol", 0xB3) => Some('≥'),
        ("symbol", 0xAE) => Some('→'),
        ("symbol", 0x6D) => Some('μ'),
        ("symbol" | "wingdings" | "webdings" | "wingdings 2" | "wingdings 3", _) => None,
        _ => char::from_u32(code).filter(|c| !private(*c) && !c.is_control()),
    }
}

/// A letter only the font of the file has a meaning for.
pub(super) fn private(letter: char) -> bool {
    matches!(letter, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{10FFFD}')
}
