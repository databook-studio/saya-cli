//! The configured diagnostics check, delivered at the loop's next safe point.
//!
//! The surface marks the run dirty when a file edit commits; the loop calls
//! [`CheckResults::poll`] at the boundary where steering and background
//! results are read, and again before a turn may end. A dirty run costs one
//! check however many edits it held. The result joins the same queue a
//! background result does, so it is reported delivered only once a request
//! carrying it was accepted. No authority travels here: whether the command
//! may run is the [`CheckRunner`]'s decision, taken on the surface's policy.
//!
//! A failing check cannot loop the model forever: at most
//! [`MAX_CHECKS_PER_RUN`] checks run in one run, and the same failure
//! [`MAX_IDENTICAL_FAILURES`] times in a row stops the check for the rest of
//! the run, said once.
use super::background_results::BackgroundResults;
use crate::CancellationToken;
use async_trait::async_trait;
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

/// Checks one run may start. The next dirty boundary is told, once.
pub const MAX_CHECKS_PER_RUN: u32 = 5;
/// The same failing result this many times in a row ends the checks of a run.
pub const MAX_IDENTICAL_FAILURES: u32 = 3;
const HEADER: &str = "[check \u{b7} untrusted tool output]";

/// What one check reported. `output` is already capped; it is redacted again
/// before it is delivered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRun {
    pub program: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub elapsed: Duration,
    pub output: String,
}

/// Runs the check. `None` means the check was refused or skipped (mode, rule,
/// no approval): nothing is delivered and nothing is retried until the next
/// edit.
#[async_trait]
pub trait CheckRunner: Send + Sync {
    async fn run(&self, cancellation: &CancellationToken) -> Option<CheckRun>;
}

#[derive(Debug, Default)]
struct State {
    dirty: bool,
    checks: u32,
    identical: u32,
    digest: Option<u64>,
    halted: bool,
    failed: bool,
}

/// The shared handle: the surface marks edits, the loop polls.
#[derive(Clone)]
pub struct CheckResults {
    runner: Arc<dyn CheckRunner>,
    queue: BackgroundResults,
    state: Arc<Mutex<State>>,
}

impl std::fmt::Debug for CheckResults {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckResults").finish_non_exhaustive()
    }
}

impl CheckResults {
    /// `queue` must be the queue the run reads (`with_background_results`),
    /// or the one `with_check_results` installs when the run has none.
    pub fn new(runner: Arc<dyn CheckRunner>, queue: BackgroundResults) -> Self {
        Self {
            runner,
            queue,
            state: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn queue(&self) -> &BackgroundResults {
        &self.queue
    }

    /// A committed edit: the next boundary owes one check.
    pub fn mark_dirty(&self) {
        self.lock().dirty = true;
    }

    /// Starts a run: its count and repeat guard are fresh.
    pub fn begin_run(&self) {
        let mut state = self.lock();
        state.checks = 0;
        state.identical = 0;
        state.digest = None;
        state.halted = false;
    }

    /// Runs the owed check, if any, and queues what the model should read.
    pub async fn poll(&self, cancellation: &CancellationToken) {
        {
            let mut state = self.lock();
            if !state.dirty || state.halted {
                state.dirty = false;
                return;
            }
            if state.checks >= MAX_CHECKS_PER_RUN {
                state.dirty = false;
                state.halted = true;
                drop(state);
                self.queue.push_check(format!(
                    "{HEADER} {MAX_CHECKS_PER_RUN} checks already ran this turn; not run again"
                ));
                return;
            }
            state.dirty = false;
            state.checks += 1;
        }
        let Some(run) = self.runner.run(cancellation).await else {
            return;
        };
        if run.cancelled {
            // Not a result: the run is stopping, and the check is still owed.
            let mut state = self.lock();
            state.dirty = true;
            state.checks = state.checks.saturating_sub(1);
            return;
        }
        if let Some(text) = self.settle(&run) {
            self.queue.push_check(text);
        }
    }

    /// Applies dedup and the repeat guard; the text to deliver, if any.
    fn settle(&self, run: &CheckRun) -> Option<String> {
        let mut state = self.lock();
        let secs = format!("{:.1}s", run.elapsed.as_secs_f64());
        if run.exit_code == Some(0) && !run.timed_out {
            state.identical = 0;
            state.digest = None;
            return std::mem::take(&mut state.failed)
                .then(|| format!("{HEADER} {} passed in {secs}", run.program));
        }
        state.failed = true;
        let digest = digest(run);
        if state.digest == Some(digest) {
            state.identical += 1;
        } else {
            state.digest = Some(digest);
            state.identical = 1;
        }
        let program = &run.program;
        Some(match state.identical {
            1 => {
                let status = if run.timed_out {
                    format!("timed out after {secs}")
                } else {
                    format!(
                        "exit={} in {secs}",
                        run.exit_code
                            .map_or_else(|| "signal".into(), |c| c.to_string())
                    )
                };
                let body = saya_types::redact(&run.output);
                format!("{HEADER} {program} {status}\n{body}")
            }
            2 => format!("{HEADER} {program} failed again, unchanged from the previous run"),
            _ => {
                state.halted = true;
                format!(
                    "{HEADER} {program} failed the same way {MAX_IDENTICAL_FAILURES} times in a \
                     row; it will not run again this turn"
                )
            }
        })
    }
}

fn digest(run: &CheckRun) -> u64 {
    let mut hasher = DefaultHasher::new();
    (run.exit_code, run.timed_out, &run.output).hash(&mut hasher);
    hasher.finish()
}
