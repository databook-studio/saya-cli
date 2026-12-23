//! Projecting the choices in `MEMORY.md` into one bounded, untrusted, labelled
//! context block on the request's user turn.
//!
//! They ride the same untrusted lane as the instruction sources, never the
//! system prompt, and `[memory] mode` and the database privacy gate have no say
//! in them: `[memory] choices` alone turns them off. "Everywhere" first, then
//! this project's, whole items only, capped at
//! [`MAX_PREFERENCE_REQUEST_BYTES`] and the request's remaining budget. The
//! file is read anew each turn; a failure yields no block and the turn proceeds.

use std::path::Path;

use saya_agent::{ContextBlock, turn_bytes};
use saya_store::{MemoryItem, MemoryScope, SqliteStateStore};

use super::sources::{HISTORY_RESERVE_FRACTION, MIN_BLOCK_BODY_BYTES, UNTRUSTED_PREFIX};

/// The user-turn label for the preferences block.
pub(crate) const PREFERENCE_BLOCK_LABEL: &str = "project-preferences";

/// Request bytes the preferences block may claim: one section's recall cap.
pub(crate) const MAX_PREFERENCE_REQUEST_BYTES: usize = 16 * 1024;

/// The fixed header line above the choices.
const HEADER: &str = "Choices the user asked you to remember:";

/// One choice as one list line, redacted again.
fn preference_line(item: &MemoryItem) -> String {
    format!("- {}", saya_types::redact(&item.text))
}

/// The block body: framing line, blank line, header, then each item under its
/// section's name.
fn body(items: &[MemoryItem]) -> String {
    let mut body = format!("{UNTRUSTED_PREFIX}\n\n{HEADER}");
    let mut section = None;
    for item in items {
        let name = match item.scope {
            MemoryScope::Everywhere => "Everywhere:",
            MemoryScope::Project(_) => "This project:",
        };
        if section != Some(name) {
            section = Some(name);
            body.push('\n');
            body.push_str(name);
        }
        body.push('\n');
        body.push_str(&preference_line(item));
    }
    body
}
/// The exact post-escape, post-wrapper request bytes one block adds.
fn cost(block: &ContextBlock) -> usize {
    turn_bytes(None, std::slice::from_ref(block), "").saturating_sub(turn_bytes(None, &[], ""))
}

/// The budget the preferences block may claim: what the request still has
/// after the system prompt, the question, and every block already pushed —
/// including the spliced instruction blocks — capped by the preference
/// ceiling and by the same history-reserve fraction the instructions honour.
pub(crate) fn remaining_request_bytes(used_so_far: usize, budget: usize) -> usize {
    budget
        .saturating_sub(used_so_far)
        .min(MAX_PREFERENCE_REQUEST_BYTES)
        .min(
            (budget * HISTORY_RESERVE_FRACTION.0 / HISTORY_RESERVE_FRACTION.1)
                .saturating_sub(used_so_far),
        )
}

/// One turn's preference projection: at most one block, plus what it held.
/// The default is the empty projection — what every refusal yields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PreferenceProjection {
    pub(crate) blocks: Vec<ContextBlock>,
    pub(crate) included: usize,
    pub(crate) omitted: usize,
}

/// Renders `items`, in the order given, into at most one block: the first that
/// does not fit stops the list, and the block ends with a visible count of what
/// was left out. A budget below the block floor drops the block entirely.
pub(crate) fn render_preferences(items: Vec<MemoryItem>, remaining: usize) -> PreferenceProjection {
    let remaining = remaining.min(MAX_PREFERENCE_REQUEST_BYTES);
    if remaining < MIN_BLOCK_BODY_BYTES {
        return PreferenceProjection::default();
    }
    let mut best = PreferenceProjection::default();
    for keep in 1..=items.len() {
        let mut body = body(&items[..keep]);
        let omitted = items.len() - keep;
        let truncated = omitted > 0;
        if truncated {
            body.push_str(&format!(
                "\n… {omitted} more preference(s) not included (budget)"
            ));
        }
        let block = ContextBlock {
            label: PREFERENCE_BLOCK_LABEL.to_string(),
            body,
            truncated,
        };
        if cost(&block) > remaining {
            break;
        }
        best = PreferenceProjection {
            blocks: vec![block],
            included: keep,
            omitted,
        };
    }
    best
}

/// Reads the choices for `root` and projects at most one block. Never errors.
pub(crate) async fn project_preferences(
    state_db: Option<&SqliteStateStore>,
    root: Option<&Path>,
    enabled: bool,
    remaining: usize,
) -> PreferenceProjection {
    match state_db {
        Some(state_db) if enabled => {
            render_preferences(crate::memory::choices(state_db, root).await, remaining)
        }
        _ => PreferenceProjection::default(),
    }
}

#[cfg(test)]
#[path = "preferences_tests.rs"]
mod preference_context_tests;
