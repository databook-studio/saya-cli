//! Reasoning replay for the stateless Responses API.
//!
//! A stateless request keeps the model's reasoning only through encrypted items
//! the previous response returned. `ChatMessage` has one reasoning string and
//! one signature string, so the adapter stores every item of a turn in the
//! signature as `[{"i":"rs_..","e":"<encrypted>"}]`. Replay parses that shape;
//! anything else (another route's signature after a provider switch) is
//! omitted, never sent. An item that would push the pair past
//! `MAX_REPLAYED_REASONING_BYTES` is dropped with a recorded reason rather than
//! the bound being raised: a request without a reasoning item is valid and
//! costs only quality and cache hits.

use crate::MAX_REPLAYED_REASONING_BYTES;
use serde::{Deserialize, Serialize};

/// Reasoning items kept per assistant turn.
pub(super) const MAX_REPLAY_ITEMS: usize = 16;
/// Longest accepted item id.
pub(super) const MAX_ITEM_ID_BYTES: usize = 128;

/// One encrypted reasoning item as the signature carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReasoningItem {
    #[serde(rename = "i")]
    pub id: String,
    #[serde(rename = "e")]
    pub encrypted: String,
}

/// Why an item was not replayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReplayDrop {
    /// The signature is not this adapter's shape, or an item is malformed.
    Unparseable,
    /// More items than [`MAX_REPLAY_ITEMS`].
    TooManyItems,
    /// The item would take the reasoning pair past the replay bound.
    OverBound,
}

impl ReplayDrop {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) const fn reason(self) -> &'static str {
        match self {
            Self::Unparseable => "reasoning signature is not a Responses item list",
            Self::TooManyItems => "more reasoning items than the replay keeps",
            Self::OverBound => "encrypted reasoning exceeds the replay bound",
        }
    }
}

/// The signature to attach to a turn and what was dropped to fit it.
#[derive(Debug, Default)]
pub(super) struct Packed {
    pub signature: Option<String>,
    pub dropped: Vec<ReplayDrop>,
}

fn well_formed(item: &ReasoningItem) -> bool {
    !item.encrypted.is_empty()
        && !item.id.is_empty()
        && item.id.len() <= MAX_ITEM_ID_BYTES
        && item
            .id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Packs the items a response returned into one signature that, with the
/// summary text of `text_len` bytes, stays within the replay bound. Items are
/// kept in order; one that does not fit is dropped and recorded.
pub(super) fn pack(items: Vec<ReasoningItem>, text_len: usize) -> Packed {
    let budget = MAX_REPLAYED_REASONING_BYTES.saturating_sub(text_len);
    let mut kept: Vec<ReasoningItem> = Vec::new();
    let mut dropped = Vec::new();
    for item in items {
        if !well_formed(&item) {
            dropped.push(ReplayDrop::Unparseable);
        } else if kept.len() >= MAX_REPLAY_ITEMS {
            dropped.push(ReplayDrop::TooManyItems);
        } else {
            kept.push(item);
            let fits = serde_json::to_string(&kept).is_ok_and(|json| json.len() <= budget);
            if !fits {
                kept.pop();
                dropped.push(ReplayDrop::OverBound);
            }
        }
    }
    let signature = if kept.is_empty() {
        None
    } else {
        serde_json::to_string(&kept).ok()
    };
    Packed { signature, dropped }
}

/// The items a stored signature carries, or why it is not replayable.
pub(super) fn unpack(signature: &str) -> Result<Vec<ReasoningItem>, ReplayDrop> {
    if signature.len() > MAX_REPLAYED_REASONING_BYTES {
        return Err(ReplayDrop::OverBound);
    }
    let items: Vec<ReasoningItem> =
        serde_json::from_str(signature).map_err(|_| ReplayDrop::Unparseable)?;
    if items.len() > MAX_REPLAY_ITEMS {
        return Err(ReplayDrop::TooManyItems);
    }
    if items.is_empty() || !items.iter().all(well_formed) {
        return Err(ReplayDrop::Unparseable);
    }
    Ok(items)
}

#[cfg(test)]
#[path = "responses_replay_tests.rs"]
mod tests;
