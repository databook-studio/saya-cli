//! Opening a run without a turn — and ending one.
//!
//! A chat session opens its run while the human is still typing: the slot is
//! claimed, the run is composed and held, and the first message the user sends
//! is the run's FIRST TURN — `run_next_turn` — rather than a run of its own.
//! `run_open` stays what a job surface calls: the same open, immediately
//! followed by the task's turn, so its behaviour and its goldens are unchanged.
//!
//! The open is what both entries share, and it is stated once here: the
//! per-turn inputs a surface hands over, the one-time composition, and the hold
//! that keeps the provider, toolset, hooks, ledger, mailbox and lease for every
//! turn of the run. The job's `request.task` stays a real, stable label —
//! `"session <id>"` for a prepared run — because every helper brief and the
//! tool advertisement read it; it is never the first message.
//!
//! The same file states the run's end for a surface that owns the whole run:
//! `run_close` for a close that is nothing more than the close, and
//! `run_finish` for the end a session's rollover or quit states — the close, the
//! implicit join, the candidate preparation and the run's one terminal record.

use super::parent_turn::RootSession;
use super::parent_turn_limits::TurnInputs;
use super::{CodingError, NativeCodingJob};
use saya_agent::{AgentEventSink, AgentMailbox, AgentOutput, TokenUsage};
use std::sync::Arc;

impl NativeCodingJob {
    /// Opens the run and runs no turn.
    ///
    /// After it, the run is open: `live_runs::run_is_open` is true for this
    /// process, no provider request has been served, no turn has ended, and the
    /// holder of the folder lease is this job. The first message is
    /// `run_next_turn`, whose request carries exactly that message — the sink is
    /// stated here for the same surface's turns, and an open with no turn
    /// reports nothing on it.
    pub(crate) async fn run_prepare(
        self: &Arc<Self>,
        _sink: &dyn AgentEventSink,
        inputs: TurnInputs,
    ) -> Result<(), CodingError> {
        // The mailbox is taken once, before anything is composed: a second open
        // of the same run is `Busy` and touches nothing the first one owns.
        let mailbox = self
            .root_mailbox
            .lock()
            .await
            .take()
            .ok_or(CodingError::Busy)?;
        // The slot is held across the composition for the same reason: an open
        // is one exclusive use of the run, and a message that arrives while it
        // is still being set up is refused `Busy` rather than racing it.
        let turn = self.root_run.claim()?;
        self.open_root_session(mailbox, &inputs).await?;
        // The open is over; the run stays open for its turns.
        drop(turn);
        Ok(())
    }

    /// The open both entries share: the surface's per-turn limits, the run's
    /// one-time composition, and the hold that keeps it for every turn.
    ///
    /// The caller owns the claimed turn slot and the taken mailbox, so the open
    /// and whatever follows it on the same call are one exclusive use.
    pub(super) async fn open_root_session(
        self: &Arc<Self>,
        mailbox: AgentMailbox,
        inputs: &TurnInputs,
    ) -> Result<Arc<RootSession>, CodingError> {
        // The policy the surface states at open bounds the first turn exactly as
        // it bounds every turn after it. Stating none leaves the run's slot as a
        // surface set it, which is how a caller states one before opening.
        if inputs.policy.is_some() {
            self.root_run.set_turn_policy(inputs.policy);
        }
        let session = Arc::new(self.compose_root(mailbox, inputs).await?);
        self.root_run.hold(Arc::clone(&session));
        Ok(session)
    }

    /// Closes the run: after it, the run is no longer open in this process and a
    /// message that arrives late is refused as one on a finished run instead of
    /// becoming another turn.
    ///
    /// This is a surface's close of a run whose turns are done — the session's
    /// quit — and never a turn's own end: a cancelled or stopped turn leaves the
    /// run open, so the next message is another turn of it.
    pub(crate) async fn run_close(&self) {
        self.root_run.close();
    }

    /// The session's quit: the run closes and the folder is given back now — to
    /// a run admitted beside it when one is still open — rather than whenever
    /// the job object goes, which its own composition keeps from happening.
    pub(crate) async fn run_quit(&self) {
        self.run_close().await;
        // Before the folder is given back: a server may be working in it.
        self.handles().end_mcp();
        self.forget_readiness_precompute();
        self.release_folder_lease();
    }

    /// Ends a run no line adopted: the give-up a slash command states, and the
    /// same release for a session that ends while its run was being prepared.
    ///
    /// The folder's lease is the job's, so it is given back here instead of when
    /// the job object goes — because the job would never go. Its composition
    /// holds the job it belongs to, and so does the advisory precompute planned
    /// for it, so a give-up that only closed the run would keep the lease, the
    /// job object and the job's record alive for the rest of the process.
    ///
    /// A run that took no turn has no outcome for a precompute to plan and no
    /// turn to continue, so its records go through the job delete path: a
    /// session that said nothing but a slash command leaves no job of its own.
    /// A run that took a turn is closed only — its record is the session's, and
    /// the session keeps it.
    ///
    /// The close gives the folder up for every run, whichever way it ends: the
    /// advisory precompute holds the job it was planned for, so the slot is
    /// cleared and the lease released here, at the run's end, rather than left
    /// to the job object's drop — which a precompute still holding the job
    /// would postpone for the rest of the process.
    pub(crate) async fn end_prepared_run(&self) -> Result<(), CodingError> {
        // Background helpers are joined before the folder is given back: a
        // helper may be reading it, and nothing may outlive the lease.
        self.stop_background().await;
        self.run_quit().await;
        if self.root_run.turns() > 0 {
            return Ok(());
        }
        super::super::job_records::discard_prepared(&self.application.state_root, self.job_id())
    }

    /// Ends a prepared run whose turns are done: the run's close, the implicit
    /// child join, the candidate preparation and the one terminal record — the
    /// tail a job surface gets from `run()`, stated for a run a session rolls
    /// over or closes.
    ///
    /// `answer` is the run's last answer as the surface recorded it, and the
    /// only thing this tail cannot read off the job: the run's turns reported
    /// their own outputs to the surface that ran them.
    ///
    /// The close is stated once, so the end is written once: a run that is
    /// already finished has nothing left to end.
    pub(crate) async fn run_finish(
        self: &Arc<Self>,
        answer: Option<String>,
    ) -> Result<(), CodingError> {
        if !self.root_run.close_once() {
            return Ok(());
        }
        self.lifecycle().enter("settle");
        self.settle_implicit_join().await;
        self.handles().end_mcp();
        self.lifecycle().enter("candidate_prepare");
        let output = AgentOutput {
            answer: answer.unwrap_or_default(),
            events: Vec::new(),
            used_bounded_sql_query: false,
            tool_metadata: Vec::new(),
            usage: TokenUsage::default(),
            learning_usage: None,
            truncated: false,
            answer_sql: None,
        };
        let result = self.prepare_at_finish(Ok(output)).await;
        self.lifecycle().enter("finalize");
        if let Err(error) = &result {
            self.latch_error(error);
        }
        let result = self.finalize_run(result).await;
        self.lifecycle()
            .finish(&self.application.store, self.job_id())
            .await;
        // The run is over: the advisory precompute holds the job it was planned
        // for, so giving the slot back is what lets a dropped job — and, in
        // place, its folder lease — go.
        self.forget_readiness_precompute();
        // The folder is the run's, and the run has ended: give it up here, so a
        // job this run started holds it from this instant rather than whenever
        // the job object happens to be dropped.
        self.release_folder_lease();
        result.map(|_| ())
    }
}
