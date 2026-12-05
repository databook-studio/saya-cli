//! The answers a card offers, in the order it offers them.
//!
//! The keys and what they mean are today's (`interactive/tui/keys/approvals`);
//! what changes here is how they are written: one answer per line, each with
//! the press that gives it, so the panel reads as a list rather than a row. A
//! session grant appears only where the call named a token — the token is the
//! offer, and the panel says what it covers.

use super::cards::{Choice, Family};
use crate::chat::Question;

/// The plan gate's yes: it opens the write surface, and is not a call's grant.
const APPROVE_PLAN: &str = "Approve plan";
/// The plan gate's no: the plan keeps being worked on.
const KEEP_PLANNING: &str = "Keep planning";
/// The one-call yes.
const ALLOW_ONCE: &str = "Allow once";
/// The refusal, spelled for the answer that grants nothing.
const DENY: &str = "Deny";
/// How a session answer states what it covers.
const COVERS: &str = "Allow for this session";
/// How the saved answer states what it covers.
const ALWAYS: &str = "Always allow in this project";

/// The answers `question` offers, given the family it belongs to.
pub(crate) fn choices(question: &Question, family: Family) -> Vec<Choice> {
    if family == Family::Plan {
        return vec![
            choice("y", APPROVE_PLAN, "approve plan"),
            choice("n", KEEP_PLANNING, "keep planning"),
            // Esc is the refusal of every card, and a plan's refusal is the
            // decision to keep planning: no answer of this card's is Deny.
            choice("Esc", KEEP_PLANNING, "keep planning"),
        ];
    }
    let mut list = vec![choice("y", ALLOW_ONCE, "allow once")];
    if let Some(token) = question.grant.as_deref() {
        list.push(choice("s", &format!("{COVERS} · {token}"), "this session"));
    }
    if let Some(prefixes) = question.always.as_deref() {
        list.push(choice(
            "p",
            &format!(
                "{ALWAYS} · {}",
                crate::grant_token::always_prefixes_phrase(prefixes)
            ),
            "always in this project",
        ));
    }
    list.push(choice("n", DENY, "deny"));
    list.push(choice("Esc", DENY, "deny"));
    list
}

/// One answer: its key, its words, and the shorter words a one-row hint gives
/// it — the same answer, said where a whole line has no room for the offer's
/// own sentence (`allow once`, `this session`, `deny`).
fn choice(key: &'static str, label: &str, short: &'static str) -> Choice {
    Choice {
        key,
        label: label.to_owned(),
        short,
    }
}
