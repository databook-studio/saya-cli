//! The session modes offered over the protocol.
//!
//! Four keep a person in the loop or narrower: `ask`, `accept-edits`,
//! `read-only` and `plan`. `plan` runs the session read-only and, when a turn
//! ends in it, puts the finished plan to the host for approval
//! (`plan_approval.rs`). A fifth, `bypass` ("Bypass permissions"), is offered
//! and accepted only when the user's own config states
//! `[permissions] allow_bypass_in_editors = true`; otherwise it is neither
//! listed nor accepted, so no peer can select it. It is the terminal's
//! `bypass` posture and nothing wider: deny rules, privacy rules and the
//! read-only SQL layer still apply.

use saya_agent::{ApprovalPolicy, PermissionMode};
use serde_json::{Value, json};

pub(super) const ASK: &str = "ask";
pub(super) const ACCEPT_EDITS: &str = "accept-edits";
pub(super) const READ_ONLY: &str = "read-only";
pub(super) const PLAN: &str = "plan";
pub(super) const BYPASS: &str = "bypass";

/// The mode an id names, or `None` for any id not offered. `bypass` is named
/// only where `allow_bypass` (the user's opt-in) holds.
pub(super) fn parse(id: &str, allow_bypass: bool) -> Option<PermissionMode> {
    match id {
        BYPASS if allow_bypass => Some(PermissionMode::Bypass),
        ASK => Some(PermissionMode::Ask),
        ACCEPT_EDITS => Some(PermissionMode::AcceptEdits),
        READ_ONLY => Some(PermissionMode::ReadOnly),
        PLAN => Some(PermissionMode::Plan),
        _ => None,
    }
}

/// Whether a mode is one of those offered: `bypass` only when allowed.
pub(super) fn offered(mode: PermissionMode, allow_bypass: bool) -> bool {
    match mode {
        PermissionMode::Bypass => allow_bypass,
        PermissionMode::Ask
        | PermissionMode::AcceptEdits
        | PermissionMode::ReadOnly
        | PermissionMode::Plan => true,
        _ => false,
    }
}

/// The id the run's posture reads as. A posture narrower than read-only reads
/// as read-only; `bypass` reads as itself (it is reachable only when allowed).
pub(super) fn id_of(posture: ApprovalPolicy) -> &'static str {
    match posture {
        ApprovalPolicy::Ask => ASK,
        ApprovalPolicy::AcceptEdits => ACCEPT_EDITS,
        ApprovalPolicy::Bypass => BYPASS,
        _ => READ_ONLY,
    }
}

/// The `modes` of a `session/new` result; `bypass` is listed last, flagged
/// dangerous, only when `allow_bypass` holds.
pub(super) fn state(current: &str, allow_bypass: bool) -> Value {
    let mut available = vec![
        json!({"id": ASK, "name": "Ask"}),
        json!({"id": ACCEPT_EDITS, "name": "Accept edits"}),
        json!({"id": READ_ONLY, "name": "Read only"}),
        json!({"id": PLAN, "name": "Plan"}),
    ];
    if allow_bypass {
        available.push(json!({
            "id": BYPASS,
            "name": "Bypass permissions",
            "_meta": {"saya": {"dangerous": true}},
        }));
    }
    json!({"currentModeId": current, "availableModes": available})
}
