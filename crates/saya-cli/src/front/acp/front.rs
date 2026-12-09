//! The session's front over the protocol: engine events become `session/update`
//! frames, and a settled turn is held for the prompt that asked for it.

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use saya_agent::{AgentEvent, AgentEventSink};

use super::peer::Peer;
use super::permission;
use super::tool_report::Calls;
use super::updates::{Chunks, Kind};
use crate::agent::tools::consent::Answer;
use crate::chat::{ChatEvent, ChatFront, ChatOutcome, Question};

/// The one line sent when a stream was cut and the answer starts over: the
/// protocol has no way to retract text already sent.
const RETRYING: &str = "retrying after a stream interruption\n";

/// What the engine's stream is turned into.
pub(super) struct Sink {
    chunks: Chunks,
    /// `[ui] show_thinking`: reasoning is shown only when the user asked for it.
    thinking: bool,
    calls: Mutex<Calls>,
    /// The words of the turn's answer so far: what its record keeps.
    answer: Mutex<String>,
}

impl Sink {
    fn calls(&self) -> std::sync::MutexGuard<'_, Calls> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl AgentEventSink for Sink {
    async fn emit(&self, event: AgentEvent) {
        match event {
            AgentEvent::AssistantText { text } => {
                self.answer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push_str(&text);
                self.chunks.push(Kind::Message, &text).await;
            }
            AgentEvent::ReasoningText { text } if self.thinking => {
                self.chunks.push(Kind::Thought, &text).await;
            }
            AgentEvent::TurnReset => {
                // The retried stream says the whole answer again.
                self.answer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clear();
                self.chunks.push(Kind::Thought, RETRYING).await;
            }
            AgentEvent::TurnStarted => self.calls().new_turn(),
            // A helper's own calls are the helper's: only the root's are reported.
            AgentEvent::ToolRequested {
                name,
                arguments,
                caller: None,
                ..
            } => {
                let call = self.calls().requested(&name, &arguments);
                self.chunks.send(call).await;
            }
            AgentEvent::ToolCompleted {
                name,
                summary,
                output,
                caller: None,
            } => {
                let update = self.calls().completed(&name, &summary, output.as_deref());
                if let Some(update) = update {
                    self.chunks.send(update).await;
                }
            }
            AgentEvent::ToolDenied {
                name,
                reason,
                caller: None,
                ..
            } => {
                let update = self.calls().denied(&name, &reason);
                if let Some(update) = update {
                    self.chunks.send(update).await;
                }
            }
            _ => {}
        }
    }
}

/// One session's front.
pub(super) struct AcpFront {
    sink: Arc<Sink>,
    ended: Mutex<Option<ChatOutcome>>,
    peer: Arc<Peer>,
    session: String,
    /// Fired when the editor cancels: a question waiting on it is a no.
    cancel: tokio::sync::watch::Sender<u64>,
}

impl AcpFront {
    pub(super) fn new(chunks: Chunks, thinking: bool, peer: Arc<Peer>, session: &str) -> Self {
        Self {
            peer,
            session: session.to_owned(),
            cancel: tokio::sync::watch::channel(0).0,
            sink: Arc::new(Sink {
                chunks,
                thinking,
                calls: Mutex::default(),
                answer: Mutex::default(),
            }),
            ended: Mutex::new(None),
        }
    }

    pub(super) fn chunks(&self) -> &Chunks {
        &self.sink.chunks
    }

    /// The editor cancelled: any question waiting on it is answered no.
    pub(super) fn cancel_questions(&self) {
        self.cancel.send_modify(|generation| *generation += 1);
    }

    /// The answer the turn said, taken once.
    pub(super) fn take_answer(&self) -> String {
        std::mem::take(
            &mut *self
                .sink
                .answer
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// How the turn that just ended settled, taken once.
    pub(super) fn take_outcome(&self) -> Option<ChatOutcome> {
        self.ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

#[async_trait]
impl ChatFront for AcpFront {
    fn sink(&self) -> Arc<dyn AgentEventSink> {
        Arc::clone(&self.sink) as Arc<dyn AgentEventSink>
    }

    /// Puts the call to the editor and waits for its answer. A cancel, a
    /// closed transport, an error or anything unclear is a no; the answer is
    /// never [`Answer::Always`].
    async fn ask(&self, question: &Question) -> Answer {
        let call = self.sink.calls().awaiting();
        let (id, tool) = match call {
            Some(call) => call,
            None => (self.sink.calls().spare_id(), String::new()),
        };
        let params = permission::request(&self.session, &id, &tool, question);
        let mut cancelled = self.cancel.subscribe();
        let reply = tokio::select! {
            reply = self.peer.request("session/request_permission", params) => reply,
            _ = cancelled.changed() => return Answer::Deny,
        };
        let answer = match reply {
            Ok(reply) => permission::answer_of(&reply, question.grant.is_some()),
            Err(_) => Answer::Deny,
        };
        if matches!(answer, Answer::Once | Answer::Session) {
            let update = self.sink.calls().granted(&id);
            if let Some(update) = update {
                self.sink.chunks.send(update).await;
            }
        }
        answer
    }

    fn can_obtain_approval(&self) -> bool {
        true
    }

    fn emit(&self, event: ChatEvent) {
        match event {
            ChatEvent::TurnEnded(outcome) => {
                *self.ended.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
            }
            // The session's own words go to the log, one redacted line, never
            // to stdout: stdout is the protocol.
            ChatEvent::Notice { message } => {
                eprintln!("saya acp: {}", super::updates::one_line(&message));
            }
            _ => {}
        }
    }
}
