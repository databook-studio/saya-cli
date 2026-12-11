//! Fitting one untrusted context block into a byte budget.
//!
//! The renderer's framing is a fixed cost, and escaping can grow a body that
//! quotes the block's own delimiters, so the cut is checked against the
//! *rendered* size and tightened until it fits. Shared by every surface that
//! puts a bounded block in front of the model (`!` command notes, the editor's
//! attached context), so the rule is stated once.

use saya_agent::{ContextBlock, render_untrusted_block};

/// `block` rendered in at most `max` bytes. A body that had to be cut is
/// flagged `truncated`, so the block itself says so inside its delimiters.
pub(crate) fn fit(mut block: ContextBlock, max: usize) -> String {
    let framing = render_untrusted_block(&ContextBlock {
        body: String::new(),
        truncated: true,
        ..block.clone()
    })
    .len();
    let mut room = max.saturating_sub(framing);
    while render_untrusted_block(&block).len() > max && room > 0 {
        block.body = clip(&block.body, room);
        block.truncated = true;
        room = room.saturating_sub(64);
    }
    render_untrusted_block(&block)
}

/// `text` cut to at most `max` bytes on a character boundary.
pub(crate) fn clip(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let at = (0..=max)
        .rev()
        .find(|at| text.is_char_boundary(*at))
        .unwrap_or(0);
    text[..at].to_owned()
}
