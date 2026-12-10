//! The session modes offered over the protocol.
//!
//! Three, all of which keep a person in the loop or narrower: `ask`,
//! `accept-edits` and `read-only`. `bypass` is never offered and never
//! accepted: unsandboxed host commands must not be selectable by a peer.

use saya_agent::{ApprovalPolicy, PermissionMode};
use serde_json::{Value, json};

pub(super) const ASK: &str = "ask";
pub(super) const ACCEPT_EDITS: &str = "accept-edits";
pub(super) const READ_ONLY: &str = "read-only";

/// The mode an id names, or `None` for any id not offered.
pub(super) fn parse(id: &str) -> Option<PermissionMode> {
    match id {
        ASK => Some(PermissionMode::Ask),
        ACCEPT_EDITS => Some(PermissionMode::AcceptEdits),
        READ_ONLY => Some(PermissionMode::ReadOnly),
        _ => None,
    }
}

/// Whether a mode is one of the three offered.
pub(super) fn offered(mode: PermissionMode) -> bool {
    matches!(
        mode,
        PermissionMode::Ask | PermissionMode::AcceptEdits | PermissionMode::ReadOnly
    )
}

/// The offered id the run's posture reads as. A posture narrower than
/// read-only reads as read-only: nothing wider is ever stated.
pub(super) fn id_of(posture: ApprovalPolicy) -> &'static str {
    match posture {
        ApprovalPolicy::Ask => ASK,
        ApprovalPolicy::AcceptEdits => ACCEPT_EDITS,
        _ => READ_ONLY,
    }
}

/// The `modes` of a `session/new` result.
pub(super) fn state(current: &str) -> Value {
    json!({
        "currentModeId": current,
        "availableModes": [
            {"id": ASK, "name": "Ask"},
            {"id": ACCEPT_EDITS, "name": "Accept edits"},
            {"id": READ_ONLY, "name": "Read only"},
        ],
    })
}
