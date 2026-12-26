//! One chat turn: the job engine behind a session's [`RunPort`].
//!
//! A session owns the run's life; this module is its one edge to the engine
//! that runs it. [`JobPort`] prepares the run, runs one turn per message, asks
//! the turn in flight to stop and closes the run — the four things [`RunPort`]
//! states — over the job's own entries, so nothing above it knows an epoch, a
//! slot or a lease.
//!
//! [`ChatTurn`] is that turn: the job's `run_next_turn` with the front's sink
//! wrapped in today's [`MetricsSink`] — the metric names a surface already
//! reads stay exactly what they were — read back as a [`ChatOutcome`] from the
//! turn's own stop, with the operator's cancel outranking it.
//!
//! Cancelling is the turn's and never the run's: the session's Esc stops the
//! child token of the turn in flight, so the next message is a fresh turn of
//! the same epoch, on the lease the run already holds.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use saya_agent::{AgentEventSink, AgentOutput, NoopEventSink};

use super::ChatOutcome;
use super::port::{PortError, Prepared, RunPort};
use super::turn_run::{ChatTurn, Forwarding};
use crate::commands::coding::{CodingError, NativeCodingJob, TurnInputs};
use crate::local_metrics::LocalMetrics;

/// The job engine behind one session's [`RunPort`].
pub(crate) struct JobPort {
    job: Arc<NativeCodingJob>,
    /// What the run is opened with, stated by the surface that composed it:
    /// taken by the one open, so a second prepare meets the job's own `Busy`.
    inputs: Mutex<Option<TurnInputs>>,
    /// The run's own counters, when the session has a scope to record into.
    metrics: Option<Arc<LocalMetrics>>,
    /// Whether the operator asked the turn in flight to stop: the job reports a
    /// cancelled turn as a failure, so this is what makes the outcome
    /// [`ChatOutcome::Cancelled`] and nothing else.
    cancelled: AtomicBool,
    /// Whether the run's one close has been stated.
    closed: AtomicBool,
    /// The typed output of the last turn this port ran: the engine's own
    /// `AgentOutput`, which the session's compaction reads its report from —
    /// the last answering call's `input_tokens` and the gates, never a
    /// rendering of them.
    last: Mutex<Option<AgentOutput>>,
    /// The engine's own error from the last prepare or turn that failed, kept
    /// beside the outcome the session reads: a surface that reports the failure
    /// (the headless run) takes it once, instead of a rendering of it.
    failed: Mutex<Option<CodingError>>,
    /// How the review after a turn ended, when it did not answer.
    review_ended: Mutex<Option<ChatOutcome>>,
}

impl JobPort {
    /// A port over `job`, opening its run with `inputs`.
    pub(crate) fn new(job: Arc<NativeCodingJob>, inputs: TurnInputs) -> Self {
        Self {
            job,
            inputs: Mutex::new(Some(inputs)),
            metrics: None,
            cancelled: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            last: Mutex::new(None),
            failed: Mutex::new(None),
            review_ended: Mutex::new(None),
        }
    }

    /// A port over a run a composition has already opened: `prepare` reports
    /// the run ready and opens nothing, because a second open of one run meets
    /// the job's own `Busy`. This is the surface that composes and opens a run
    /// itself (a `RunComposition`) and hands the session only its turns.
    pub(crate) fn opened(job: Arc<NativeCodingJob>) -> Self {
        Self {
            job,
            inputs: Mutex::new(None),
            metrics: None,
            cancelled: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            last: Mutex::new(None),
            failed: Mutex::new(None),
            review_ended: Mutex::new(None),
        }
    }

    fn review_ending(&self) -> MutexGuard<'_, Option<ChatOutcome>> {
        self.review_ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The same port, recording every metric its turns report into `metrics`:
    /// the run's own counters, so a surface reads the same names it always did.
    pub(crate) fn with_metrics(mut self, metrics: Arc<LocalMetrics>) -> Self {
        self.metrics = Some(metrics);
        self
    }

    fn inputs(&self) -> MutexGuard<'_, Option<TurnInputs>> {
        self.inputs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The prompt of the review that follows the turn just run, when
    /// `[ai.review] auto` asks for one and the turn changed files.
    fn auto_review_prompt(&self) -> Option<String> {
        let application = self.job.application();
        let auto = self.job.runtime_config().resolved.roles.review_auto;
        let last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let tools = last
            .as_ref()
            .map_or(&[][..], |output| &output.tool_metadata);
        let review_running = self
            .job
            .approval_mode()
            .review_flag()
            .load(Ordering::Acquire);
        super::auto_review::decide(
            auto,
            tools,
            review_running,
            crate::slash::review::request(Some(application.root_path()), ""),
        )
    }

    /// The engine's error from the last prepare or turn that failed, taken
    /// once by the surface above: the error as the engine stated it.
    pub(crate) fn take_failure(&self) -> Option<CodingError> {
        self.failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// The typed output of the last turn this port ran, taken once by the
    /// surface above it: the turn's own report, as the engine stated it.
    pub(crate) fn take_output(&self) -> Option<AgentOutput> {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

#[async_trait]
impl RunPort for JobPort {
    async fn prepare(&self) -> Result<Prepared, String> {
        // The run's profile and workspace are the composition's to state; the
        // job states that it opened, which is what the session needs here.
        // `None` is a run the composition already opened: opening it a second
        // time would meet the job's own `Busy`.
        let Some(inputs) = self.inputs().take() else {
            return Ok(Prepared::default());
        };
        if let Err(error) = self.job.run_prepare(&NoopEventSink, inputs).await {
            let sentence = error.to_string();
            *self.failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
            return Err(sentence);
        }
        Ok(Prepared::default())
    }

    fn server_notices(&self) -> Vec<String> {
        let mcp = self.job.handles().mcp();
        mcp.map(|mcp| mcp.notices()).unwrap_or_default()
    }

    async fn next_turn(
        &self,
        sink: Arc<dyn AgentEventSink>,
        prompt: String,
    ) -> Result<ChatOutcome, PortError> {
        // This turn's cancel is the operator's, stated during it: a message
        // after it starts the next one uncancelled.
        self.cancelled.store(false, Ordering::Release);
        self.failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        self.review_ending().take();
        self.job.data_hold().new_turn();
        // A helper's own tool calls join this turn's stream, stamped with the
        // helper's id, so a surface draws one block per helper (`02` §3.6).
        // Stated for the turn and cleared when the turn ends, however it ends.
        let forwarded = Forwarding::new(&self.job, Arc::clone(&sink));
        let turn = ChatTurn::new(
            &self.job,
            self.metrics.clone(),
            &self.cancelled,
            (&self.last, &self.failed),
        );
        let outcome = turn.run(sink.as_ref(), &prompt).await;
        // `[ai.review] auto`: a build turn that changed files is followed by one
        // read-only review turn, on the review endpoint when one is named.
        if matches!(outcome, Ok(ChatOutcome::Answered))
            && let Some(review) = self.auto_review_prompt()
        {
            // The turn's own posture, restored when it ends on every way out.
            if let Ok(_posture) =
                super::review_posture::ReviewPosture::enter(&self.job.approval_mode())
            {
                // The request was answered whatever the review comes to: its
                // ending is kept apart, for a surface that must report it.
                // What the request read stays stated for it: the review is
                // not saved.
                let data_derived = self.job.turn_data_derived();
                match turn.run(sink.as_ref(), &review).await {
                    Ok(ChatOutcome::Answered) | Err(_) => {}
                    Ok(ended) => *self.review_ending() = Some(ended),
                }
                drop(self.job.take_unfinished());
                self.job.take_answered();
                self.job.note_turn_data_derived(data_derived);
            }
        }
        drop(forwarded);
        outcome
    }

    fn take_review_ending(&self) -> Option<ChatOutcome> {
        self.review_ending().take()
    }

    fn steer(&self, text: &str) -> Result<(), saya_agent::SteeringError> {
        self.job.steer_turn(text)
    }

    async fn cancel_turn(&self) {
        // The turn's own stop signal, and never the run's: the run keeps its
        // epoch, its lease and its turns, so the next message is one of them.
        self.cancelled.store(true, Ordering::Release);
        if let Some(turn) = self.job.turn_cancellation() {
            turn.cancel();
        }
    }

    async fn close(&self) {
        // The run's close, stated once and only by the session's own quit: a
        // cancelled turn, a stopped one and a further message all leave the run
        // open.
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        // The session's quit ends its background helpers and waits for them
        // before the run's close: nothing of the session outlives it.
        self.job.stop_background().await;
        self.job.run_quit().await;
    }
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
