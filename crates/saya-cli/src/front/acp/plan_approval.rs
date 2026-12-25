//! The plan handoff: when a turn ends in `plan` mode, its answer is the plan,
//! and it is put to the host as a `session/request_permission` with two
//! options. Approving leaves plan mode for the mode the session came from;
//! anything else (keeping, a cancel, an error, an unknown option) stays in plan
//! mode. Approving states the mode by the rules of `session/set_mode`, and the
//! same prompt then carries the plan out as a turn of its own.

use serde_json::{Value, json};

use super::front::AcpFront;
use super::session::Session;
use super::updates::one_line;

const APPROVE: &str = "approve_plan";
const KEEP: &str = "keep_planning";
/// The most of a plan sent to the host, in characters.
const MAX_PLAN_CHARS: usize = 8_000;

/// The request's params for `plan`.
fn request(session: &str, plan: &str) -> Value {
    let text: String = saya_types::redact(plan)
        .chars()
        .take(MAX_PLAN_CHARS)
        .collect();
    let text = crate::front::acp::approval::cleaned(&text.into());
    json!({
        "sessionId": session,
        "toolCall": {
            "toolCallId": "plan",
            "title": "Approve plan",
            "kind": "switch_mode",
            "status": "pending",
            "content": [{"type": "content", "content": {"type": "text", "text": text}}],
        },
        "options": [
            {"optionId": APPROVE, "name": "Approve plan", "kind": "allow_once"},
            {"optionId": KEEP, "name": "Keep planning", "kind": "reject_once"},
        ],
    })
}

impl AcpFront {
    /// Puts the plan to the host: whether it was approved. A cancel, a closed
    /// transport, an error or anything unclear keeps planning.
    pub(super) async fn ask_plan(&self, plan: &str) -> bool {
        let mut cancelled = self.cancel.subscribe();
        let reply = tokio::select! {
            reply = self.peer.request("session/request_permission", request(&self.session, plan)) => reply,
            _ = cancelled.changed() => return false,
        };
        reply.is_ok_and(|reply| {
            reply["outcome"]["outcome"] == "selected" && reply["outcome"]["optionId"] == APPROVE
        })
    }
}

impl Session {
    /// After a turn that ended: offers the plan it made, if it made one in plan
    /// mode, and leaves plan mode if the host approves it. `true` when it did:
    /// the plan is then to be carried out.
    pub(super) async fn offer_plan(&self) -> bool {
        let Some(plan) = self.plan.borrow_mut().take() else {
            return false;
        };
        let Some(back) = self.planning.get() else {
            return false;
        };
        if !self.front.ask_plan(&plan).await {
            return false;
        }
        if let Err(message) = self.set_mode(back) {
            eprintln!(
                "saya acp: the plan was approved but the mode did not change: {}",
                one_line(&message)
            );
            return false;
        }
        let update =
            json!({"sessionUpdate": "current_mode_update", "currentModeId": self.mode_id()});
        self.chunks().send(update).await;
        let options = super::options::config_options(self);
        let update = json!({"sessionUpdate": "config_option_update", "configOptions": options});
        self.chunks().send(update).await;
        // Leaving plan moves the session back to its build endpoint.
        self.settle_phase().await;
        true
    }
}
