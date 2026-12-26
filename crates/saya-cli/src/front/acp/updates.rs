//! What a session says to the editor: `session/update` frames, the coalescing
//! of streamed text into chunks, and how a settled turn maps to a stop reason.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::Mutex;

use super::server::Out;
use super::wire;
use crate::chat::ChatOutcome;
use saya_agent::BudgetDimension;

/// A pending chunk is sent once it holds this many bytes ...
const CHUNK_BYTES: usize = 4096;
/// ... or once its first text has waited this long.
const CHUNK_WAIT: Duration = Duration::from_millis(25);

/// The one `session/update` notification frame for `update`.
pub(super) fn frame(session: &str, update: Value) -> String {
    wire::notification(
        "session/update",
        json!({ "sessionId": session, "update": update }),
    )
}

/// Which stream a chunk belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Message,
    Thought,
}

impl Kind {
    fn tag(self) -> &'static str {
        match self {
            Self::Message => "agent_message_chunk",
            Self::Thought => "agent_thought_chunk",
        }
    }
}

struct Pending {
    kind: Kind,
    text: String,
    /// A timer is already waiting to flush this text.
    timed: bool,
}

/// Streamed text, coalesced: many small deltas become few frames, in order, and
/// nothing is held past [`CHUNK_WAIT`] or the end of the turn.
#[derive(Clone)]
pub(super) struct Chunks {
    out: Out,
    session: Arc<str>,
    pending: Arc<Mutex<Pending>>,
}

impl Chunks {
    pub(super) fn new(out: Out, session: &str) -> Self {
        Self {
            out,
            session: Arc::from(session),
            pending: Arc::new(Mutex::new(Pending {
                kind: Kind::Message,
                text: String::new(),
                timed: false,
            })),
        }
    }

    pub(super) async fn push(&self, kind: Kind, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut pending = self.pending.lock().await;
        if pending.kind != kind {
            self.flush_locked(&mut pending).await;
            pending.kind = kind;
        }
        pending.text.push_str(text);
        if pending.text.len() >= CHUNK_BYTES {
            self.flush_locked(&mut pending).await;
        } else if !pending.timed {
            pending.timed = true;
            let this = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(CHUNK_WAIT).await;
                let mut pending = this.pending.lock().await;
                pending.timed = false;
                this.flush_locked(&mut pending).await;
            });
        }
    }

    /// Sends whatever is held. A turn's end calls it before the turn answers.
    pub(super) async fn flush(&self) {
        let mut pending = self.pending.lock().await;
        self.flush_locked(&mut pending).await;
    }

    async fn flush_locked(&self, pending: &mut Pending) {
        if pending.text.is_empty() {
            return;
        }
        let text = std::mem::take(&mut pending.text);
        let update = json!({
            "sessionUpdate": pending.kind.tag(),
            "content": { "type": "text", "text": text },
        });
        self.out.send(frame(&self.session, update)).await;
    }

    /// One whole frame, after anything already held, so order is kept.
    pub(super) async fn send(&self, update: Value) {
        let mut pending = self.pending.lock().await;
        self.flush_locked(&mut pending).await;
        self.out.send(frame(&self.session, update)).await;
    }

    /// One extension notification, from a caller that cannot wait: it goes out
    /// after anything already held.
    pub(super) fn notify(&self, method: &'static str, params: Value) {
        let this = self.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let mut pending = this.pending.lock().await;
                this.flush_locked(&mut pending).await;
                let frame = super::wire::notification(method, params);
                this.out.send(frame).await;
            });
        }
    }
}

/// How a settled turn answers `session/prompt`.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// The `stopReason`, and a sentence to say first when the turn paused.
    Reason(&'static str, Option<String>),
    /// An engine failure: the redacted one-line message.
    Failed(String),
}

pub(super) fn stop_of(outcome: &ChatOutcome) -> Stop {
    match outcome {
        ChatOutcome::Answered => Stop::Reason("end_turn", None),
        ChatOutcome::Cancelled => Stop::Reason("cancelled", None),
        ChatOutcome::Paused { message, .. } => Stop::Reason("end_turn", Some(one_line(message))),
        ChatOutcome::Stopped(budget) => Stop::Reason(
            match budget.dimension {
                BudgetDimension::ReportedTokens
                | BudgetDimension::RequestContextBytes
                | BudgetDimension::RequestContextWindow => "max_tokens",
                _ => "max_turn_requests",
            },
            None,
        ),
        ChatOutcome::Failed { message } => Stop::Failed(one_line(message)),
    }
}

pub(super) use crate::render::one_line;
