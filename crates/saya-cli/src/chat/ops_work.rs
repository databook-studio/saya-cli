//! `/work`, `/bg` and `/stop`: the running work, as a chat session sees it.
//!
//! One operation, two surfaces: the full-screen drawer and the line surface
//! both list, start and stop background helpers through [`RunWork`]. It holds
//! the run's job and adds no policy of its own: `/bg` is the model's
//! `helpers` call with `background: true` (same admission, cap and refusals),
//! and the words each answer says are stated here once, so the two surfaces
//! cannot describe the same helper differently.

use std::sync::Arc;

use async_trait::async_trait;

use crate::commands::coding::{CodingError, HelperRow, NativeCodingJob};
use crate::slash::StopTarget;

/// What `/work` says with nothing to list.
pub(crate) const NOTHING_RUNNING: &str =
    "no running work: no job or background helper is running (/bg <task> starts a helper)";

/// What `/bg` says where no result could come back to the model.
pub(crate) const NOT_HERE: &str =
    "background helpers are not available here: this surface cannot deliver their results";

/// What `/stop` says with no run to stop anything in.
pub(crate) const NO_RUN: &str = "no run is open: there are no background helpers to stop";

/// The running work of a run, for the surfaces that list and steer it. A
/// trait so a surface holds the one operation without holding the job.
#[async_trait]
pub(crate) trait Work: Send + Sync {
    /// The rows both surfaces list: every background helper still running and
    /// the finished ones kept for a while.
    fn rows(&self) -> Vec<HelperRow>;

    /// `/work` as lines: the rows, then the helpers a turn holds in the
    /// foreground, when it holds any.
    async fn listing(&self) -> String;

    /// `/bg <task>`: a read-only explore helper in the background. The words
    /// say which helper started, or why none did.
    async fn start(&self, task: &str) -> Result<String, String>;

    /// `/stop <id|all>`: background helpers stopped at the user's word. Each
    /// stopped helper says "stopped by user" itself, once, when it has ended.
    fn stop(&self, target: &StopTarget) -> Result<String, String>;

    /// Whether `id` names a background helper that still works.
    fn is_background(&self, id: &str) -> bool;

    /// States that a call of `id`'s own waits for the operator, or no longer
    /// does, so its row says so.
    fn note_waiting(&self, id: &str, waiting: bool);

    /// How many background helpers still work.
    fn running(&self) -> usize {
        self.rows().iter().filter(|row| row.is_running()).count()
    }
}

/// The work of one run's job.
#[derive(Clone)]
pub(crate) struct RunWork {
    job: Arc<NativeCodingJob>,
}

impl RunWork {
    /// The work of `job`.
    pub(crate) fn new(job: Arc<NativeCodingJob>) -> Self {
        Self { job }
    }
}

#[async_trait]
impl Work for RunWork {
    fn rows(&self) -> Vec<HelperRow> {
        self.job.background_rows()
    }

    async fn listing(&self) -> String {
        listing(&self.rows(), self.job.active_helpers().await)
    }

    async fn start(&self, task: &str) -> Result<String, String> {
        if !self.job.delivers_background() {
            return Err(NOT_HERE.to_owned());
        }
        match self.job.start_background_helper(task).await {
            Ok(id) => Ok(started(&id)),
            Err(error) => Err(refused(&error)),
        }
    }

    fn stop(&self, target: &StopTarget) -> Result<String, String> {
        let stopped = match target {
            StopTarget::All => self.job.stop_background_helpers(),
            StopTarget::Helper(id) => usize::from(
                saya_types::AgentId::parse(id).is_ok_and(|id| self.job.stop_background_helper(&id)),
            ),
        };
        stop_words(target, stopped)
    }

    fn is_background(&self, id: &str) -> bool {
        self.rows()
            .iter()
            .any(|row| row.id == id && row.is_running())
    }

    fn note_waiting(&self, id: &str, waiting: bool) {
        self.job.note_background_waiting(id, waiting);
    }

    fn running(&self) -> usize {
        self.job.background_running()
    }
}

/// A helper's ask line, `Helper <id> wants to <verb> for job <job>`, as the
/// id and the subject a background helper's card carries: `<id>: <verb>`.
pub(crate) fn background_subject(caller: &str) -> Option<(String, String)> {
    let rest = caller.strip_prefix("Helper ")?;
    let (id, rest) = rest.split_once(" wants to ")?;
    let verb = rest.rsplit_once(" for job ").map_or(rest, |(verb, _)| verb);
    (!id.is_empty() && !id.contains(' ') && !verb.is_empty())
        .then(|| (id.to_owned(), format!("{id}: {verb}")))
}

/// The rows as printed lines, under one heading.
pub(crate) fn listing(rows: &[HelperRow], foreground: usize) -> String {
    let mut lines = Vec::new();
    if rows.is_empty() && foreground == 0 {
        return NOTHING_RUNNING.to_owned();
    }
    if !rows.is_empty() {
        lines.push("Running work:".to_owned());
        lines.extend(rows.iter().map(|row| format!("  {}", row.line())));
    }
    if foreground > 0 {
        lines.push(format!(
            "{foreground} helper{} working for the current turn",
            if foreground == 1 { "" } else { "s" }
        ));
    }
    lines.join("\n")
}

/// What `/bg` says once a helper started.
fn started(id: &str) -> String {
    format!(
        "started {id} (explore) in the background: /work lists it, and its result joins your next message"
    )
}

/// Why `/bg` started nothing, in the model path's own words.
fn refused(error: &CodingError) -> String {
    match error {
        CodingError::InvalidRequest => {
            "/bg needs a task and a read-only explore helper type this job offers".to_owned()
        }
        other => other.to_string(),
    }
}

/// What `/stop` says for `stopped` helpers stopped.
pub(crate) fn stop_words(target: &StopTarget, stopped: usize) -> Result<String, String> {
    match (target, stopped) {
        (StopTarget::All, 0) => Err("no background helper is running".to_owned()),
        (StopTarget::All, 1) => Ok("stopping 1 background helper".to_owned()),
        (StopTarget::All, count) => Ok(format!("stopping {count} background helpers")),
        (StopTarget::Helper(id), 0) => Err(format!("no background helper {id} is running")),
        (StopTarget::Helper(id), _) => Ok(format!("stopping {id}")),
    }
}

#[cfg(test)]
#[path = "ops_work_tests.rs"]
mod tests;
