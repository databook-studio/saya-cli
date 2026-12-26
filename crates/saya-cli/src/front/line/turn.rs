//! One line's turn, read off the stream its front renders.
//!
//! The chat turn reports everything on that one stream, so the session's
//! bookkeeping reads it there: the usage every attempt reported — a failed
//! attempt's consumed receipt and a retried round's included, which no settled
//! output could carry — the post-turn extraction call's usage, and the answer
//! the reader saw. Folding that into the session's accumulator is what the old
//! turn body's `take_answering_usage` settle did: an absent report is not a
//! reported zero, and a cancelled turn still spent what it consumed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use saya_agent::{
    AgentEvent, AgentEventSink, AgentMetric, AnsweringObservation, TokenUsage, UsageCall,
};

use crate::answering_receipts::{AnsweringReceipts, add_usage};
use crate::chat::ChatOutcome;
use crate::interactive::SessionUsage;

/// The most undelivered steers held at once; the surface allows far fewer.
const WAITING_MAX: usize = 16;

/// One turn's stream, read as the session's bookkeeping before it is rendered.
#[derive(Default)]
pub(crate) struct TurnStream {
    usage: TurnUsage,
    /// The answer the turn said, as the reader saw it streamed.
    said: Mutex<String>,
    /// Steered messages sent into the turn that the loop has not reported
    /// delivered, oldest first.
    waiting: Mutex<std::collections::VecDeque<String>>,
    /// The ones it has, each with where in the answer it arrived.
    delivered: Mutex<Vec<saya_store::RedactedSteer>>,
    /// Whether the turn asked the operator a question: the turn that follows is
    /// that question's answer, so it is the same question and not the next one.
    asked: AtomicBool,
    /// A tool call ended the response being streamed: the next text opens a
    /// new paragraph.
    broken: AtomicBool,
}

impl TurnStream {
    fn record(&self, event: &AgentEvent) {
        self.usage.record(event);
        match event {
            AgentEvent::AssistantText { text } => self.say(text),
            // A call the root made ends the response before it: the text after
            // the call is a new response, a paragraph of its own.
            AgentEvent::ToolRequested { caller: None, .. } => {
                self.broken.store(true, Ordering::SeqCst);
            }
            // Steered words reached the model: the answer so far is closed — the
            // text after it is the model's answer to them, a paragraph of its
            // own — and each steer is kept where it arrived.
            AgentEvent::Steered { count } => self.deliver(*count),
            // A question the turn put to the reader: the next line is its
            // answer, and the question the turn was asked is still open.
            AgentEvent::ClarificationNeeded { .. } => self.asked.store(true, Ordering::SeqCst),
            // A retried attempt's answer replaces the partial one it discards,
            // so the turn's words are rolled back with it.
            AgentEvent::TurnReset => self.said().clear(),
            _ => {}
        }
    }

    /// A message the operator steered into the turn: it waits here until the
    /// loop reports it delivered, so the record states what reached the model.
    pub(crate) fn note_steer(&self, text: &str) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.len() < WAITING_MAX {
            waiting.push_back(text.to_owned());
        }
    }

    /// Appends streamed text, opening a new paragraph when a tool call ended
    /// the response before it.
    fn say(&self, text: &str) {
        let mut said = self.said();
        if self.broken.swap(false, Ordering::SeqCst)
            && !text.is_empty()
            && !said.is_empty()
            && !said.ends_with("\n\n")
        {
            said.push_str("\n\n");
        }
        said.push_str(text);
    }

    fn deliver(&self, count: u32) {
        let mut said = self.said();
        let kept = said.trim_end().len();
        said.truncate(kept);
        if kept > 0 {
            said.push_str("\n\n");
        }
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let mut delivered = self
            .delivered
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for _ in 0..count {
            let Some(text) = waiting.pop_front() else {
                break;
            };
            delivered.push(saya_store::RedactedSteer { text, after: kept });
        }
    }

    /// Whether the turn that just settled asked the operator a question, taken
    /// once: the next turn continues that question rather than starting one.
    pub(crate) fn take_asked(&self) -> bool {
        self.asked.swap(false, Ordering::SeqCst)
    }

    /// What the turn said and spent, taken once at its settlement.
    pub(crate) fn take(&self) -> TurnRecord {
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        TurnRecord {
            totals: self.usage.take(),
            answer: std::mem::take(&mut *self.said()),
            steers: std::mem::take(
                &mut *self
                    .delivered
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner),
            ),
        }
    }

    fn said(&self) -> MutexGuard<'_, String> {
        self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One turn's usage, as its own stream reported it.
#[derive(Default)]
struct TurnUsage {
    /// The answering rounds: `Answer` usage and a failed attempt's consumed
    /// receipt, summed the way the terminal sink summed them.
    answering: AnsweringReceipts,
    /// The extraction call's usage; `None` when the provider reported none.
    learning: Mutex<Option<TokenUsage>>,
    /// The last answering report itself, not the sum of them: the last request
    /// is what the model's window was measured against, and a meter over the
    /// sum of a turn's rounds would overstate it.
    latest: Mutex<Option<TokenUsage>>,
    /// The costs the turn's calls reported, summed: what the provider priced
    /// this turn at, or `None` when no call reported a cost.
    cost: Mutex<Option<u64>>,
}

impl TurnUsage {
    fn record(&self, event: &AgentEvent) {
        self.answering.record(event);
        if let AgentEvent::Usage {
            call: UsageCall::Answer,
            usage,
        }
        | AgentEvent::FailedAttemptUsage { usage } = event
        {
            *self.latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(*usage);
            if let Some(cost) = usage.cost_micros {
                let mut total = self.cost.lock().unwrap_or_else(PoisonError::into_inner);
                *total = Some(total.unwrap_or(0).saturating_add(cost));
            }
        }
        if let AgentEvent::Usage {
            call: UsageCall::Extraction,
            usage,
        } = event
        {
            let mut learning = self.learning.lock().unwrap_or_else(PoisonError::into_inner);
            add_usage(learning.get_or_insert_default(), *usage);
        }
    }

    fn take(&self) -> TurnTotals {
        TurnTotals {
            answering: self.answering.take(),
            learning: self
                .learning
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
            latest: self
                .latest
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
            cost_micros: self
                .cost
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        }
    }
}

/// What one settled turn hands the session: how it ended, what it said, and
/// what it spent.
pub(crate) struct SettledTurn {
    pub(crate) outcome: ChatOutcome,
    pub(crate) record: TurnRecord,
}

/// One turn's words and totals, taken at its settlement.
pub(crate) struct TurnRecord {
    pub(crate) totals: TurnTotals,
    pub(crate) answer: String,
    /// The messages steered into the turn that the loop delivered, each with
    /// where in `answer` it arrived.
    pub(crate) steers: Vec<saya_store::RedactedSteer>,
}

/// One turn's totals, each absent when the provider reported nothing.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct TurnTotals {
    pub(crate) answering: Option<TokenUsage>,
    pub(crate) learning: Option<TokenUsage>,
    /// The turn's last answering report as it arrived: the request the model's
    /// window was measured against, which the summed `answering` cannot state.
    pub(crate) latest: Option<TokenUsage>,
    /// What the turn's calls reported they cost, summed; `None` when none did.
    pub(crate) cost_micros: Option<u64>,
}

impl TurnTotals {
    /// Folds this turn into the session's accumulator as today's settle did, on the model the turn ran on: an
    /// answered turn adds its answering usage only when the provider reported
    /// any (a silent provider adds nothing), while a failed or cancelled turn
    /// counts the call it consumed even at zero — absent is not a reported
    /// zero. The extraction call is recorded only when it reported.
    pub(crate) fn fold_into(&self, session: &mut SessionUsage, model: &str, outcome: &ChatOutcome) {
        // Every settled turn is one request this session made, even when the
        // provider completed it without reporting usage: the count is separate
        // from the reported-usage turns, so a silent provider is not "no
        // requests yet". A turn a spending limit paused at its start sent none.
        let unsent = matches!(outcome, ChatOutcome::Paused { guard: "cost", .. })
            && self.answering.is_none();
        if !unsent {
            session.count_request();
        }
        match outcome {
            ChatOutcome::Failed { .. } | ChatOutcome::Cancelled => {
                if let Some(usage) = &self.answering {
                    session.record_call(model, usage);
                }
            }
            ChatOutcome::Answered | ChatOutcome::Stopped(_) | ChatOutcome::Paused { .. } => {
                if let Some(usage) = &self.answering {
                    session.record(model, usage);
                }
            }
        }
        session.record_learning(self.learning);
    }
}

/// The turn's stream, read for the session before the front renders it: events
/// and metrics pass through unchanged and in order.
pub(crate) struct StreamSink {
    inner: Arc<dyn AgentEventSink>,
    stream: Arc<TurnStream>,
}

impl StreamSink {
    pub(crate) fn new(inner: Arc<dyn AgentEventSink>, stream: Arc<TurnStream>) -> Self {
        Self { inner, stream }
    }
}

#[async_trait]
impl AgentEventSink for StreamSink {
    async fn emit(&self, event: AgentEvent) {
        self.stream.record(&event);
        self.inner.emit(event).await;
    }

    async fn observe_answering(&self, observation: AnsweringObservation) {
        self.inner.observe_answering(observation).await;
    }

    async fn metric(&self, metric: AgentMetric) {
        self.inner.metric(metric).await;
    }

    async fn background_exit(&self, text: &str) {
        self.inner.background_exit(text).await;
    }
}
