//! The engine's event stream, turned into `session/update` frames: text
//! chunks, tool calls, usage, the plan. One sink per session; the front reads
//! back what a turn left in it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use saya_agent::{AgentEvent, AgentEventSink, UsageCall};
use serde_json::json;

use super::children::Children;
use super::plan;
use super::tool_report::Calls;
use super::turn_usage::TurnUsage;
use super::updates::{Chunks, Kind};
use crate::interactive::session::tasks::SessionTasks;
use crate::plugins::memory::TypedWords;

/// What the engine's stream is turned into.
pub(super) struct Sink {
    pub(super) chunks: Chunks,
    /// `[ui] show_thinking`: reasoning is shown only when the user asked for it.
    pub(super) thinking: bool,
    pub(super) calls: Mutex<Calls>,
    /// The words of the turn's answer so far: what its record keeps.
    pub(super) answer: Mutex<String>,
    /// The session's task list: read when the model writes it, for a plan update.
    pub(super) tasks: Mutex<Option<SessionTasks>>,
    /// Where `remember` leaves what it saved.
    pub(super) typed: Mutex<Option<Arc<TypedWords>>>,
    /// The model's context window in tokens; zero when it is not known, and
    /// then no usage update is sent.
    pub(super) window: AtomicU64,
    /// What this prompt's answering calls reported so far.
    pub(super) usage: Mutex<TurnUsage>,
    /// The input tokens of the last answering call the provider reported:
    /// what the context was measured at. Zero until one reported.
    pub(super) measured: AtomicU64,
    /// The session's helpers, announced as child sessions: stated once the
    /// session is composed.
    pub(super) children: std::sync::OnceLock<std::sync::Arc<Children>>,
    /// The phase a route change is said in: stated by the session when a prompt
    /// starts.
    pub(super) phase: Mutex<&'static str>,
    /// The escalation the turn accepted, taken once by the session at the
    /// turn's end to move its phase.
    pub(super) escalated: Mutex<Option<saya_agent::RouteChange>>,
}

impl Sink {
    pub(super) fn calls(&self) -> std::sync::MutexGuard<'_, Calls> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn chunks(&self) -> &Chunks {
        &self.chunks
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
                // The retried stream says the whole answer again; the wait
                // that follows says so to the client.
                self.answer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clear();
            }
            // One whole frame per wait: a host reads the line's shape.
            AgentEvent::ProviderWaiting {
                cause,
                seconds,
                attempt,
                limit,
            } => {
                let line = crate::provider_words::waiting(cause, seconds, attempt, limit);
                self.chunks
                    .send(json!({
                        "sessionUpdate": "agent_thought_chunk",
                        "content": { "type": "text", "text": format!("{line}\n") },
                    }))
                    .await;
            }
            AgentEvent::TurnStarted => self.calls().new_turn(),
            AgentEvent::ModelRouteChanged { change } => {
                let phase = *self.phase.lock().unwrap_or_else(PoisonError::into_inner);
                self.chunks
                    .send(super::session_ops::phase_models::route_update(
                        phase, &change,
                    ))
                    .await;
                if change.reason == saya_agent::RouteReason::Escalate {
                    *self
                        .escalated
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner) = Some(change);
                }
            }
            AgentEvent::Usage {
                call: UsageCall::Answer,
                usage,
            } => {
                self.usage
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .add(&usage);
                self.measured.store(usage.input_tokens, Ordering::Relaxed);
                let size = self.window.load(Ordering::Relaxed);
                if size > 0 {
                    self.chunks
                        .send(plan::usage(usage.input_tokens, size))
                        .await;
                }
            }
            AgentEvent::ToolCompleted {
                name, caller: None, ..
            } if name == "checklist" => {
                let list = self
                    .tasks
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                    .map(SessionTasks::current);
                if let Some(list) = list {
                    self.chunks.send(plan::plan(&list)).await;
                }
            }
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
                let mut update = self.calls().completed(&name, &summary, output.as_deref());
                if name == crate::plugins::memory::NAME {
                    let typed = self.typed.lock().unwrap_or_else(PoisonError::into_inner);
                    let saved = typed.as_ref().and_then(|typed| typed.take_saved());
                    if let (Some(update), Some(saved)) = (&mut update, saved) {
                        update["_meta"]["saya"]["memory"] = super::memory::saved(&saved);
                    }
                }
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
