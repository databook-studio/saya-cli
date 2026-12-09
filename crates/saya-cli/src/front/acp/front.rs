//! The session's front over the protocol: engine events become `session/update`
//! frames, and a settled turn is held for the prompt that asked for it.

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use saya_agent::{AgentEvent, AgentEventSink};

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
            AgentEvent::AssistantText { text } => self.chunks.push(Kind::Message, &text).await,
            AgentEvent::ReasoningText { text } if self.thinking => {
                self.chunks.push(Kind::Thought, &text).await;
            }
            AgentEvent::TurnReset => self.chunks.push(Kind::Thought, RETRYING).await,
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
}

impl AcpFront {
    pub(super) fn new(chunks: Chunks, thinking: bool) -> Self {
        Self {
            sink: Arc::new(Sink {
                chunks,
                thinking,
                calls: Mutex::default(),
            }),
            ended: Mutex::new(None),
        }
    }

    pub(super) fn chunks(&self) -> &Chunks {
        &self.sink.chunks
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

    /// Nobody to ask until approvals cross the protocol: every call put to this
    /// front is denied without waiting, the closed shape.
    async fn ask(&self, _question: &Question) -> Answer {
        Answer::Deny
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
