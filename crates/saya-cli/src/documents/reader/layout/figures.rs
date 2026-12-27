//! Numbers in text that is read from the right. A number keeps its own order;
//! where a percent sign, a currency sign or a minus stands beside it follows
//! from the letters before it, as the rules for mixed directions say.

use super::script::{digit, hebrew, right_to_left};

/// The strong letters read last before a place, as far as the line tells.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(super) enum Before {
    Unknown,
    Arabic,
    /// Hebrew, or letters that run from the left.
    Other,
}

impl Before {
    pub(super) fn after(self, text: &str) -> Self {
        let strong = |c: &char| right_to_left(*c) || c.is_alphabetic();
        match text.chars().rfind(strong) {
            Some(c) if right_to_left(c) && !hebrew(c) => Self::Arabic,
            Some(_) => Self::Other,
            None => self,
        }
    }
}

fn percent(text: &str) -> bool {
    matches!(text, "%" | "\u{66a}" | "\u{2030}" | "\u{609}" | "\u{60a}")
}

/// Signs that join a number they touch.
pub(super) fn joins_number(text: &str) -> bool {
    percent(text)
        || matches!(text, "#" | "$" | "\u{b0}" | "\u{b1}")
        || matches!(
            text.chars().next(),
            Some('\u{a2}'..='\u{a5}' | '\u{20a0}'..='\u{20cf}')
        )
}

/// Digits that never take a sign with them, whatever stands before.
fn arabic_digits(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{660}'..='\u{669}' | '\u{66b}' | '\u{66c}'))
}

/// How many signs at the start of `rest` begin a number shown with them on its
/// right. `rest` is what is still to be read, its numbers turned round.
pub(super) fn signs_before(rest: &[String], before: Before) -> usize {
    let signs = rest.iter().take_while(|text| joins_number(text)).count();
    let number = &rest[signs..];
    let digits = number
        .iter()
        .take_while(|text| text.chars().all(|c| digit(c) || ".,:/".contains(c)))
        .count();
    if signs == 0 || digits == 0 || arabic_digits(&number[0]) {
        return 0;
    }
    // A Latin word shown on the left of the number is read before it.
    let word = number[digits..]
        .iter()
        .find(|text| !text.trim().is_empty())
        .is_some_and(|text| Before::Unknown.after(text) == Before::Other);
    if before == Before::Arabic && !word {
        0
    } else {
        signs
    }
}

/// How many signs at the start of `rest` belong to the number just read, which
/// is shown on their right.
pub(super) fn signs_after(number: &str, rest: &[String], before: Before) -> usize {
    if arabic_digits(number) || before == Before::Arabic {
        return 0;
    }
    rest.iter()
        .take_while(|text| joins_number(text))
        // A percent sign is written after its number unless a rule says other.
        .take_while(|text| before == Before::Other || !percent(text))
        .count()
}

/// Whether a cell is one figure with nothing beside it.
pub(super) fn alone(cell: &[String]) -> bool {
    let mut letters = cell.iter().flat_map(|text| text.chars());
    cell.iter().any(|text| text.chars().any(digit))
        && !letters.any(|c| c.is_whitespace() || c.is_alphabetic())
}

/// A figure alone in its cell, shown with its minus on the left, was set from
/// the left: the minus is read first. `cell` is turned round.
pub(super) fn minus_first(cell: &mut [String]) {
    let minus = |text: Option<&String>| {
        text.is_some_and(|text| matches!(text.as_str(), "-" | "+" | "\u{2212}"))
    };
    if minus(cell.last()) && !minus(cell.first()) {
        cell.rotate_right(1);
    }
}
