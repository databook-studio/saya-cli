//! One root turn and what the run remembers of it: an answered turn joins the
//! history as it is; any other joins it with what the agent had written and
//! how the turn ended, so the next turn knows the request was made.

use std::sync::Arc;
use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;
use saya_agent::{
    AgentEvent, AgentEventSink, AgentMetric, AgentOutput, AnsweringObservation, CancellationReason,
    ContextCompaction, ToolDiagnostic,
};

use super::parent_turn::RootSession;
use super::{CodingError, NativeCodingJob};
use crate::chat::ChatOutcome;
use crate::commands::coding::TurnStop;
use crate::commands::coding::rewind::RewindCheckpoint;
use crate::turn_ending::{self, Unfinished};

/// The most bytes of a stopped turn's words that are kept.
const SPOKEN_MAX_BYTES: usize = 64 * 1024;

impl NativeCodingJob {
    /// Runs one root turn and records it in the run's history.
    pub(super) async fn run_turn(
        &self,
        session: &RootSession,
        sink: &dyn AgentEventSink,
        prompt: String,
    ) -> Result<AgentOutput, CodingError> {
        self.root_run.note_turn_stop(None);
        self.root_run.note_unfinished(None);
        let spoken = Spoken::new(sink, self.data_hold());
        let before = self.newest_checkpoint();
        let result = self.answer_turn(session, &spoken, prompt.clone()).await;
        let cancelled = self.root_run.ended_stop() == Some(CancellationReason::User);
        // A stop that found the answer complete cut only the work after it.
        let answered = result.is_ok() && self.turn_stop().is_none();
        self.root_run.note_answered(answered);
        let mut outcome = if answered {
            ChatOutcome::Answered
        } else {
            ChatOutcome::from_stop(self.turn_stop(), cancelled)
        };
        if let (ChatOutcome::Answered, Err(error)) = (&outcome, &result) {
            outcome = ChatOutcome::Failed {
                message: error.to_string(),
            };
        }
        let data_derived = spoken.data_derived();
        self.root_run.note_data_derived(data_derived);
        let words = spoken.take();
        match turn_ending::of_outcome(&outcome) {
            None => {
                if let Ok(output) = &result {
                    session
                        .history
                        .record(&prompt, &output.answer, data_derived);
                }
            }
            Some(ending) => {
                let mut ending = ending.with_files(self.changed_since(before));
                if let Some(TurnStop::Paused { limit, .. }) = self.turn_stop() {
                    ending.limit = limit.and_then(|limit| limit.kept());
                }
                let answer = match &result {
                    Ok(output) if words.is_empty() => output.answer.clone(),
                    _ => words,
                };
                session.history.record(
                    &prompt,
                    &turn_ending::replayed(&answer, Some(&ending)),
                    data_derived,
                );
                self.root_run
                    .note_unfinished(Some(Unfinished { answer, ending }));
            }
        }
        result
    }

    /// How the turn that just ended without an answer did so, taken once.
    pub(crate) fn take_unfinished(&self) -> Option<Unfinished> {
        self.root_run.take_unfinished()
    }

    /// Whether the last turn's answer was complete, taken once: a stop a
    /// surface saw after that leaves the turn answered.
    pub(crate) fn take_answered(&self) -> bool {
        self.root_run.take_answered()
    }

    pub(crate) fn data_hold(&self) -> &Arc<crate::data_hold::DataHold> {
        self.root_run.data_hold()
    }

    pub(crate) fn adopt_data_hold(&self, hold: Arc<crate::data_hold::DataHold>) {
        self.root_run.adopt_data_hold(hold);
    }

    /// Whether the last turn read database data: what a surface saves it as.
    pub(crate) fn turn_data_derived(&self) -> bool {
        self.root_run.data_derived()
    }

    /// Restates it, after a turn the surface saves nothing of has run.
    pub(crate) fn note_turn_data_derived(&self, data_derived: bool) {
        self.root_run.note_data_derived(data_derived);
    }

    fn newest_checkpoint(&self) -> Option<RewindCheckpoint> {
        self.rewind_store().list().ok()?.pop()
    }

    /// The paths that differ between the checkpoint a turn began on and the
    /// newest one now: empty when the turn changed nothing or it is not known.
    fn changed_since(&self, before: Option<RewindCheckpoint>) -> Vec<String> {
        let Some(after) = self.newest_checkpoint() else {
            return Vec::new();
        };
        let began = before.as_ref().map_or(&[][..], |c| c.entries.as_slice());
        if before.as_ref().is_some_and(|c| c.turn == after.turn) {
            return Vec::new();
        }
        let mut changed: Vec<String> = after
            .entries
            .iter()
            .filter(|entry| !began.contains(entry))
            .map(|entry| entry.path.clone())
            .collect();
        changed.extend(
            began
                .iter()
                .filter(|old| !after.entries.iter().any(|new| new.path == old.path))
                .map(|old| old.path.clone()),
        );
        changed
    }
}

/// What the agent has written so far in this turn.
#[derive(Default)]
struct Said {
    words: String,
    /// A tool call came since the last words.
    broke: bool,
    /// Where the current provider attempt's words begin.
    attempt: usize,
    /// The turn read database data.
    data_derived: bool,
}

/// The turn's sink, keeping the words the agent writes as they pass.
struct Spoken<'a> {
    downstream: &'a dyn AgentEventSink,
    said: Mutex<Said>,
    /// Told the moment the turn reads data, before the next request.
    hold: &'a crate::data_hold::DataHold,
}

impl<'a> Spoken<'a> {
    fn new(downstream: &'a dyn AgentEventSink, hold: &'a crate::data_hold::DataHold) -> Self {
        Self {
            downstream,
            hold,
            said: Mutex::default(),
        }
    }

    fn take(&self) -> String {
        std::mem::take(&mut self.lock().words)
    }

    fn data_derived(&self) -> bool {
        self.lock().data_derived
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Said> {
        self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn note(&self, event: &AgentEvent) {
        let mut said = self.lock();
        if crate::data_replay::reads_data(event) {
            said.data_derived = true;
            self.hold.hold();
        }
        match event {
            AgentEvent::AssistantText { text } if said.words.len() < SPOKEN_MAX_BYTES => {
                // Text after a tool call opens a paragraph of its own.
                if std::mem::take(&mut said.broke) && !said.words.is_empty() {
                    said.words.push_str("\n\n");
                }
                said.words.push_str(text);
            }
            AgentEvent::ToolRequested { caller: None, .. } => said.broke = true,
            AgentEvent::TurnStarted => said.attempt = said.words.len(),
            // A retry replaces what its own attempt wrote, nothing earlier.
            AgentEvent::TurnReset => {
                let attempt = said.attempt;
                said.words.truncate(attempt);
                said.broke = true;
            }
            _ => {}
        }
    }
}

#[async_trait]
impl AgentEventSink for Spoken<'_> {
    fn observe_compaction(&self, observation: ContextCompaction) {
        self.downstream.observe_compaction(observation);
    }

    async fn observe_tool(&self, diagnostic: ToolDiagnostic) {
        self.downstream.observe_tool(diagnostic).await;
    }

    async fn emit(&self, event: AgentEvent) {
        self.note(&event);
        self.downstream.emit(event).await;
    }

    async fn background_exit(&self, text: &str) {
        self.downstream.background_exit(text).await;
    }

    async fn observe_answering(&self, observation: AnsweringObservation) {
        self.downstream.observe_answering(observation).await;
    }

    async fn metric(&self, metric: AgentMetric) {
        self.downstream.metric(metric).await;
    }
}

#[cfg(test)]
#[path = "parent_unfinished_tests.rs"]
mod tests;
