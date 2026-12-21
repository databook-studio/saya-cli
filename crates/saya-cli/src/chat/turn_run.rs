//! One turn of a run and its helper forwarding, split from [`super::turn`]:
//! [`ChatTurn`] is the job's `run_next_turn` read back as a chat turn, and
//! [`Forwarding`] states the stream a turn's helpers join.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use saya_agent::{AgentEventSink, AgentOutput};

use super::ChatOutcome;
use super::port::PortError;
use crate::commands::coding::{CodingError, NativeCodingJob};
use crate::local_metrics::LocalMetrics;
use crate::metrics_sink::MetricsSink;

/// One turn of a run: the job's `run_next_turn`, read back as a chat turn.
pub(crate) struct ChatTurn<'a> {
    job: &'a NativeCodingJob,
    /// The run's counters, if the session has a scope to record them in.
    metrics: Option<Arc<LocalMetrics>>,
    /// The port's memory of the operator's cancel, read once the turn ended: a
    /// cancelled turn reports a failure of its own, and this says which.
    cancelled: &'a AtomicBool,
    /// Where this turn's typed output is left for the surface: the turn's own
    /// report, kept beside the outcome it settled on.
    output: &'a Mutex<Option<AgentOutput>>,
    /// Where the engine's error is left when the turn did not answer.
    failed: &'a Mutex<Option<CodingError>>,
}

impl<'a> ChatTurn<'a> {
    pub(crate) fn new(
        job: &'a NativeCodingJob,
        metrics: Option<Arc<LocalMetrics>>,
        cancelled: &'a AtomicBool,
        (output, failed): (
            &'a Mutex<Option<AgentOutput>>,
            &'a Mutex<Option<CodingError>>,
        ),
    ) -> Self {
        Self {
            job,
            metrics,
            cancelled,
            output,
            failed,
        }
    }

    /// Runs the turn: `prompt` is the operator's own words, and `sink` is the
    /// front's stream, which the run's metrics are recorded beside.
    pub(crate) async fn run(
        &self,
        sink: &dyn AgentEventSink,
        prompt: &str,
    ) -> Result<ChatOutcome, PortError> {
        // The front's own sink, with the run's counters recorded beside it: the
        // metrics reach the surface under the names it already reads.
        let metrics = MetricsSink::new(sink, self.metrics.clone());
        match self.job.run_next_turn(&metrics, prompt).await {
            Ok(output) => {
                // The turn's own report is kept for the surface above: a
                // session's compaction states its trigger over this figure.
                *self.output.lock().unwrap_or_else(PoisonError::into_inner) = Some(output);
                Ok(self.read())
            }
            Err(CodingError::Busy) => Err(PortError::Busy),
            Err(error) => {
                let sentence = error.to_string();
                *self.failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
                // A turn that ended on its own stop — the operator's cancel, a
                // guard, a failure — says so in the stop it latched. A refusal
                // that latched none (a finished run, a managed checkout) is the
                // engine's own sentence, for the front to show.
                match self.read() {
                    ChatOutcome::Answered => Err(PortError::Failed(sentence)),
                    ended => Ok(ended),
                }
            }
        }
    }

    /// How this turn ended, as the chat side of it.
    fn read(&self) -> ChatOutcome {
        ChatOutcome::from_stop(self.job.turn_stop(), self.cancelled.load(Ordering::Acquire))
    }
}

/// One turn's forwarding: the run's stream, read by every helper the turn
/// launches, cleared when the turn is over — a helper launched by a later turn
/// joins that turn's stream and never this one's.
pub(super) struct Forwarding<'a> {
    job: &'a NativeCodingJob,
}

impl<'a> Forwarding<'a> {
    /// States `sink` as the stream this turn's helpers join.
    pub(super) fn new(job: &'a NativeCodingJob, sink: Arc<dyn AgentEventSink>) -> Self {
        job.set_helper_forward(Some(sink));
        Self { job }
    }
}

impl Drop for Forwarding<'_> {
    fn drop(&mut self) {
        self.job.set_helper_forward(None);
    }
}
