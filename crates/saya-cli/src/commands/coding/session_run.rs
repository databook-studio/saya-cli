//! A job's run driven by the session engine.
//!
//! [`NativeCodingJob::run`] opens the run and runs the task's turn in one call.
//! This entry runs the same task through the engine a session drives — prepare,
//! one turn, close — and ends the job the way `run` does, so a surface
//! can choose its driver without choosing a different job.

use super::{CodingError, NativeCodingJob, TurnInputs};
use saya_agent::{AgentEventSink, AgentOutput};
use std::sync::Arc;

impl NativeCodingJob {
    /// Runs the job's task as the first turn of a session over its run, with
    /// the run's end the one [`NativeCodingJob::run`] states. The turn carries
    /// no session inputs: it is the job's own request, so the model is sent
    /// what a job root sends.
    pub async fn run_as_session(
        self: &Arc<Self>,
        sink: Arc<dyn AgentEventSink>,
    ) -> Result<AgentOutput, CodingError> {
        let task = self.request.task.clone();
        let skills = self.load_skills();
        self.run_as_session_seeded(sink, Vec::new(), task, skills, Arc::default())
            .await
    }

    /// The same, with the conversation the run begins with — the settled
    /// (prompt, answer) pairs of the session it continues, oldest first — and
    /// the message this turn carries: a run that continues a session says a new
    /// thing, not the job's first task. `documents` are the ones the message
    /// brought.
    pub(crate) async fn run_as_session_seeded(
        self: &Arc<Self>,
        sink: Arc<dyn AgentEventSink>,
        seed: Vec<crate::chat::SettledTurn>,
        task: String,
        skills: Arc<crate::plugins::skills::Skills>,
        documents: Arc<crate::documents::shelf::Shelf>,
    ) -> Result<AgentOutput, CodingError> {
        // The one open of this run: a job whose mailbox is gone is already
        // running or ran, and is refused before the run is set up.
        if self.root_mailbox.lock().await.is_none() {
            return Err(CodingError::Busy);
        }
        let inputs = TurnInputs::for_job(seed, &skills, &documents);
        self.drive(Box::pin(crate::chat::run_headless_task(
            self, sink, inputs, task,
        )))
        .await
    }
}
