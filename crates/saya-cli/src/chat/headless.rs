//! A headless run on the session engine: no operator, one turn.
//!
//! `saya -p` opens a job and states one task. Instead of a call of its own into
//! the job, it drives the task through the same engine a session does: a
//! [`ChatSession`] over a [`JobPort`], which prepares the run and runs the task
//! as the run's first turn. The composition stays the caller's — the job and the
//! [`TurnInputs`] it states — so what the model is sent is exactly what the job
//! root sends; only the way the run is driven is shared with the session.
//!
//! The front has nobody to ask: every call put to it is denied without waiting,
//! the same closed shape any front with no operator has.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{AgentEventSink, AgentOutput};

use super::{ChatEvent, ChatFront, ChatSession, JobPort, Question};
use crate::agent::tools::consent::Answer;
use crate::commands::coding::{CodingError, NativeCodingJob, TurnInputs};

/// The front of a run nobody sits at: it carries the sink the caller chose and
/// answers every question with a refusal.
struct HeadlessFront {
    sink: Arc<dyn AgentEventSink>,
}

#[async_trait]
impl ChatFront for HeadlessFront {
    fn sink(&self) -> Arc<dyn AgentEventSink> {
        Arc::clone(&self.sink)
    }

    async fn ask(&self, _question: &Question) -> Answer {
        Answer::Deny
    }

    fn emit(&self, _event: ChatEvent) {}
}

/// Runs `task` as the first turn of `job`'s run, on a session over the job
/// engine, and returns what the turn answered or the engine's own error for it.
///
/// The run is prepared with `inputs`, the turn runs on `sink`, and the session
/// closes the run. The caller owns what follows the turn (the job's end), as it
/// does for a job run in one call.
pub(crate) async fn run_task(
    job: &Arc<NativeCodingJob>,
    sink: Arc<dyn AgentEventSink>,
    inputs: TurnInputs,
    task: String,
) -> Result<AgentOutput, CodingError> {
    let port = Arc::new(JobPort::new(Arc::clone(job), inputs));
    let session = ChatSession::new(
        Arc::clone(&port) as Arc<dyn super::RunPort>,
        Arc::new(HeadlessFront { sink }),
    );
    session.open().await;
    if matches!(session.state(), super::SessionState::Degraded) {
        return Err(port.take_failure().unwrap_or(CodingError::Busy));
    }
    session.send(task).await;
    let _ = session.quit().await;
    match port.take_output() {
        Some(output) => Ok(output),
        None => Err(port.take_failure().unwrap_or(CodingError::Busy)),
    }
}
