use super::{CodingError, NativeCodingJob};
use saya_agent::{AgentError, AgentEventSink, AgentOutput, ProviderError};
use saya_types::CodingRunFailure;
use std::sync::Arc;

/// The turn a run is driven around, boxed: a run's frame stays the size it was
/// when `run` held the turn inline, so a deeply nested caller is not asked for
/// more stack than it had.
pub(super) type TurnFuture<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<AgentOutput, CodingError>> + Send + 'a>,
>;

impl NativeCodingJob {
    /// Whether the launch scan has landed its summary yet: the fact a test
    /// waits on, and nothing a surface reads — no message is ever held for a
    /// scan.
    #[cfg(all(test, unix))]
    pub(crate) fn workspace_summary_ready(&self) -> bool {
        self.root_run
            .session()
            .is_some_and(|session| session.summary_ready())
    }

    /// Runs the existing native loop with shared root/child budgets. Always
    /// settles scheduled work before returning, even if the parent fails.
    ///
    /// One job object is one root run: it opens the run, runs the task's one
    /// turn on it and closes it. A message after that is `run_next_turn`'s
    /// (another turn of a run still open), and `resume` stays the between-
    /// process continuation.
    pub async fn run(
        self: &Arc<Self>,
        sink: &dyn AgentEventSink,
    ) -> Result<AgentOutput, CodingError> {
        // The mailbox is taken once, before anything is composed: a second
        // run of this job is `Busy` and touches nothing the first still owns.
        let mailbox = self
            .root_mailbox
            .lock()
            .await
            .take()
            .ok_or(CodingError::Busy)?;
        // A job's root run offers the same skills a session does.
        let inputs = TurnInputs::for_job(Vec::new(), &self.load_skills(), &Arc::default());
        self.drive(Box::pin(self.open_root(sink, mailbox, inputs)))
            .await
    }

    /// The run around one root turn, whoever drives that turn: the run's
    /// liveness, the durable cancel owner, the end-of-run settle and the one
    /// finish. `run()` drives the task's turn directly; a session engine
    /// drives it through its own prepare and turn and hands the same end
    /// here, so a job ends the same way whichever engine ran it.
    ///
    /// The run is this call's, and it is closed on every exit path — the
    /// normal one and a dropped run alike — so a message can never land on a
    /// run that ended.
    pub(super) async fn drive(
        self: &Arc<Self>,
        turn: TurnFuture<'_>,
    ) -> Result<AgentOutput, CodingError> {
        let monitor_stop = saya_agent::CancellationToken::new();
        let _closed = self.root_run.closable();
        let mut guard = RunGuard {
            root: self.cancellation.clone(),
            monitor: monitor_stop.clone(),
            armed: true,
        };
        let work = async {
            self.lifecycle().enter("run_setup");
            // The run's one-time setup and its one turn; the run is closed as
            // soon as that turn ended, so a message now is a finished run.
            let result = turn.await;
            self.root_run.close();
            // The implicit join comes FIRST: a job that delegated without
            // awaiting must still end with its children's work in the candidate,
            // and the owner preparation below refuses while a child is live.
            self.lifecycle().enter("settle");
            self.settle_implicit_join().await;
            // Direct mode: the owner prepares the candidate once the root loop
            // has ended; a preparation failure is not a root failure.
            self.lifecycle().enter("candidate_prepare");
            let result = self.prepare_at_finish(result).await;
            self.lifecycle().enter("finalize");
            if let Err(error) = &result {
                self.latch_error(error);
            }
            if result.is_err() && self.cancellation.reason().is_none() {
                self.cancellation.cancel_with_reason(
                    self.ledger
                        .cancellation_token()
                        .reason()
                        .unwrap_or(saya_agent::CancellationReason::OwnerFailure),
                );
            }
            monitor_stop.cancel();
            result
        };
        // The durable cancel owner stays live through the implicit child join.
        // Both futures remain owned here and stop together if this run is dropped.
        let (result, ()) = tokio::join!(work, self.watch_cancel(monitor_stop.clone()));
        let result = self.finalize_run(result).await;
        self.lifecycle()
            .finish(&self.application.store, self.job_id())
            .await;
        guard.armed = false;
        result
    }
    /// The implicit join at the end of a run: when the root stopped while a
    /// schedule was still live (a job that delegated and never awaited), join
    /// it so the run never ends with live children. Helpers write the shared
    /// working checkout W directly, so a finished child has nothing to
    /// merge and there is no lease to release — the join is the whole of the
    /// end-of-run settle. Nothing happens when no schedule was live.
    ///
    /// `run_finish` states the same join for a prepared run whose turns are
    /// done, so a session's rollover settles its children exactly as `run()`
    /// does.
    pub(super) async fn settle_implicit_join(&self) {
        // Background helpers end with the session, never by waiting for them.
        self.stop_background().await;
        if self.active.lock().await.is_none() {
            return;
        }
        if let Err(error) = self.join().await {
            self.latch_error(&error);
        }
    }

    pub(super) async fn watch_cancel(&self, stop: saya_agent::CancellationToken) {
        use saya_agent::{BudgetDimension, CancellationReason};
        let owner = self.ledger.cancellation_token();
        let remaining = self.ledger.remaining().await;
        // The durable poll is its own task, not one arm of the wait below: a
        // read an owner has in flight is held until that owner is polled again,
        // and parked here — the state a second surface reads a status in — the
        // read would keep the store's ONE connection while the surface that
        // needs it waits out the pool's acquisition timeout.
        let mut durable =
            super::cancel_poll::Poll::start(self.application.store.clone(), self.job_id().clone());
        let reason = tokio::select! {
            biased;
            _=owner.cancelled()=>owner.reason().unwrap_or(CancellationReason::OwnerFailure),
            _=wait_for_deadline(remaining)=>{
                owner.cancel_with_reason(CancellationReason::Budget(BudgetDimension::ElapsedTime));
                owner.reason().unwrap_or(CancellationReason::Budget(BudgetDimension::ElapsedTime))
            },
            _=stop.cancelled()=>return,
            reason=durable.reason()=>reason,
        };
        self.cancellation.cancel_with_reason(reason);
    }
}

async fn wait_for_deadline(deadline: Option<std::time::Duration>) {
    match deadline {
        Some(deadline) => tokio::time::sleep(deadline).await,
        None => std::future::pending().await,
    }
}

/// Keep fixed owner categories; provider text is never sent to presentation or storage.
fn map_root_error(
    error: AgentError,
    configured_max_output_tokens: Option<u32>,
    backstop: Option<CodingRunFailure>,
) -> CodingError {
    match error {
        AgentError::Provider(ProviderError::OutputTruncated { .. }) => CodingError::OutputLimit {
            configured: configured_max_output_tokens,
        },
        // A progress stop names its guard; the loop's own class is only a
        // fallback for a stop that arrived without one.
        // Nothing was sent: the run pauses on the person's own limit.
        AgentError::Provider(ProviderError::SpendingLimit(stop)) => CodingError::Failed(Box::new(
            CodingRunFailure::root(saya_types::CodingFailureClass::Cost).with_guard(
                stop.limit,
                Some(stop.limit_micros),
                Some(stop.spent_micros),
                stop.message,
            ),
        )),
        AgentError::Progress(stop) => {
            CodingError::Failed(Box::new(super::failure::progress_failure(*stop)))
        }
        error => {
            if let Some(failure) = backstop {
                return CodingError::Failed(Box::new(failure));
            }
            let mut failure = CodingRunFailure::root(
                saya_harness::coding::coordinator::classify_agent_failure(&error),
            );
            // Saya's own sentence for what the transport learned; never the
            // provider's text.
            if let AgentError::Provider(provider) = &error {
                failure.message = provider
                    .failure_kind()
                    // Unreachable keeps the class's own wording, which also
                    // says what to run in a terminal.
                    .filter(|kind| *kind != saya_agent::ProviderFailureKind::Unreachable)
                    .and_then(crate::provider_words::sentence)
                    .map(Into::into);
            }
            CodingError::Failed(Box::new(failure))
        }
    }
}

#[cfg(all(test, unix))]
#[path = "parent_tests.rs"]
mod parent_tests;

#[path = "parent_arming.rs"]
mod parent_arming;
#[path = "parent_control.rs"]
mod parent_control;
#[path = "parent_images.rs"]
mod parent_images;
#[path = "parent_loop.rs"]
mod parent_loop;
#[path = "parent_plugins.rs"]
mod parent_plugins;
#[path = "parent_prepare.rs"]
mod parent_prepare;
#[path = "parent_progress.rs"]
mod parent_progress;
#[path = "parent_run.rs"]
mod parent_run;
#[path = "parent_setup.rs"]
mod parent_setup;
#[path = "parent_turn.rs"]
mod parent_turn;
#[path = "parent_unfinished.rs"]
mod parent_unfinished;
#[path = "user_shell.rs"]
mod user_shell;
pub(super) use parent_run::RootRun;
#[path = "parent_turn_limits.rs"]
mod parent_turn_limits;
pub(crate) use parent_turn_limits::RunPlugins;
pub(crate) use parent_turn_limits::TurnInputs;

#[cfg(all(test, unix))]
#[path = "parent_turn_fixture.rs"]
pub(crate) mod parent_turn_fixture;

/// The scripted provider the chat and coding rows drive. It holds no Unix-only
/// call, and the candidates' preflight row — which runs on every host — drives
/// it, so only the Unix-only turn fixtures below stay gated.
#[cfg(test)]
#[path = "parent_turn_provider.rs"]
pub(crate) mod parent_turn_provider;

#[cfg(all(test, unix))]
#[path = "parent_turn_tests.rs"]
mod parent_turn_tests;

#[cfg(all(test, unix))]
#[path = "parent_turn_steer_tests.rs"]
mod parent_turn_steer_tests;

#[cfg(all(test, unix))]
#[path = "parent_turn_arming_tests.rs"]
mod parent_turn_arming_tests;

#[cfg(all(test, unix))]
#[path = "parent_turn_arming_elapsed_tests.rs"]
mod parent_turn_arming_elapsed_tests;

#[cfg(all(test, unix))]
#[path = "parent_arming_fixture.rs"]
mod parent_arming_fixture;

struct RunGuard {
    root: saya_agent::CancellationToken,
    monitor: saya_agent::CancellationToken,
    armed: bool,
}
impl Drop for RunGuard {
    fn drop(&mut self) {
        self.monitor.cancel();
        if self.armed {
            self.root
                .cancel_with_reason(saya_agent::CancellationReason::OwnerFailure);
        }
    }
}
