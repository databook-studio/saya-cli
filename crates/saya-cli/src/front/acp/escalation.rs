//! A stuck run's offer to move to the stronger endpoint, put to the host as a
//! `session/request_permission` with `_meta.saya.escalation` so a client can
//! render it specially, and the two session methods that route work onto the
//! review and escalate roles. Nothing is run or written by asking: only a
//! clear "switch" answer moves, and anything else stays.

use std::rc::Rc;

use serde_json::{Value, json};

use super::front::AcpFront;
use super::updates::one_line;
use super::wire::{self, BUSY, RESOURCE_NOT_FOUND};
use crate::chat::EscalationAsk;
use crate::front::acp::server::Server;

const SWITCH: &str = "allow_once";
const STAY: &str = "reject_once";

/// The request's params for `ask`.
fn request(session: &str, id: u64, ask: &EscalationAsk) -> Value {
    let reason = crate::front::acp::approval::cleaned(&one_line(&ask.reason).into());
    json!({
        "sessionId": session,
        "toolCall": {
            "toolCallId": format!("escalate-{id}"),
            "title": format!("Switch to {} for this task?", one_line(ask.target())),
            "kind": "switch_mode",
            "status": "pending",
            "content": [{"type": "content", "content": {"type": "text", "text": reason}}],
        },
        "options": [
            {"optionId": SWITCH, "name": "Switch", "kind": "allow_once"},
            {"optionId": STAY, "name": "Stay", "kind": "reject_once"},
        ],
        "_meta": {"saya": {"escalation": {
            "profile": ask.profile,
            "model": ask.model,
            "reason": reason,
        }}},
    })
}

impl AcpFront {
    /// Puts the offer to the host: whether it said switch. A cancel, a closed
    /// transport, an error or anything unclear stays.
    pub(super) async fn put_escalation(&self, id: u64, ask: &EscalationAsk) -> bool {
        let mut cancelled = self.cancel.subscribe();
        let reply = tokio::select! {
            reply = self.peer.request("session/request_permission", request(&self.session, id, ask)) => reply,
            _ = cancelled.changed() => return false,
        };
        reply.is_ok_and(|reply| {
            reply["outcome"]["outcome"] == "selected" && reply["outcome"]["optionId"] == SWITCH
        })
    }
}

impl Server {
    /// `_saya/session/review`: the review turn `/review` starts, on the review
    /// role's endpoint, read-only. Answers like a prompt when the turn ends.
    pub(in crate::front::acp) fn review_session(
        self: &Rc<Self>,
        id: &Value,
        params: &Value,
    ) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        if let Err(refusal) = crate::slash::review::request(Some(&session.cwd), "") {
            return Some(wire::error(id, RESOURCE_NOT_FOUND, &refusal));
        }
        if session.busy.replace(true) {
            return Some(wire::error(
                id,
                BUSY,
                "a prompt is running on this session: review when it ends",
            ));
        }
        self.builtin(id, session, "/review".to_owned(), false);
        None
    }

    /// `_saya/session/escalate`: the same switch `/escalate` makes, now.
    pub(in crate::front::acp) fn escalate_session(
        self: &Rc<Self>,
        id: &Value,
        params: &Value,
    ) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        if session.busy.replace(true) {
            return Some(wire::error(
                id,
                BUSY,
                "a prompt is running on this session: escalate when it ends",
            ));
        }
        let id = id.clone();
        self.answering(id.clone(), None, async move |reply| {
            let done = session.escalate_now().await;
            session.busy.set(false);
            let frame = match done {
                Ok(()) => wire::response(&id, session.phase_answer()),
                Err((code, words)) => wire::error(&id, code, &words),
            };
            reply.send(frame).await;
        });
        None
    }
}
