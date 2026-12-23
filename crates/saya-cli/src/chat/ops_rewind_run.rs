//! The run behind `/undo` and `/rewind`: its own checkpoint store, read and
//! restored through the one rewind operation the job already owns.
//!
//! This is the only adapter a surface needs to hand the two commands their run;
//! it adds no restore of its own. The words of a turn are the surface's — a
//! checkpoint record holds paths and versions, never a message — so they are
//! left out here rather than guessed.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use super::{Checkpoint, Checkpoints, Restored};
use crate::commands::coding::NativeCodingJob;

/// The run's own checkpoints.
pub(crate) struct RunCheckpoints {
    job: Arc<NativeCodingJob>,
}

impl RunCheckpoints {
    /// The checkpoints of `job`.
    pub(crate) fn new(job: Arc<NativeCodingJob>) -> Self {
        Self { job }
    }
}

#[async_trait]
impl Checkpoints for RunCheckpoints {
    async fn checkpoints(&self) -> Result<Vec<Checkpoint>, String> {
        let listed = self
            .job
            .rewind_store()
            .list()
            .map_err(|error| error.to_string())?;
        Ok(listed
            .into_iter()
            .map(|checkpoint| Checkpoint {
                turn: checkpoint.turn,
                files: checkpoint.entries.len(),
                run_turn: checkpoint.run_turn,
                first_words: None,
            })
            .collect())
    }

    fn state_missing_after(&self, turn: u32) -> bool {
        let store = self.job.rewind_store();
        store.capture_failure().is_some()
            || store
                .list()
                .is_ok_and(|all| all.iter().any(|c| c.turn > turn && c.after_gap))
    }

    async fn restore_start(&self) -> Result<Restored, String> {
        let done = self.job.restore_to_start().await?;
        Ok(Restored {
            restored: done.files,
            changed_elsewhere: done.skipped,
        })
    }

    fn last_turn_edited(&self) -> bool {
        // An uncaptured state may hold an edit: `/undo` then says why it cannot.
        if self.job.rewind_store().capture_failure().is_some() {
            return true;
        }
        let now = self.job.run_turn_now();
        match self
            .job
            .rewind_store()
            .list()
            .ok()
            .and_then(|mut all| all.pop())
        {
            Some(last) => last.run_turn.is_none() || last.run_turn == now,
            None => true,
        }
    }

    async fn restore(&self, turn: u32) -> Result<Restored, String> {
        let result = self
            .job
            .model_rewind(Some(&turn.to_string()), None)
            .await
            .map_err(|error| error.to_string())?;
        Ok(Restored {
            restored: changed_paths(&result),
            changed_elsewhere: skipped_paths(&result),
        })
    }
}

/// The paths one restore changed, whichever way it changed them: a rewritten
/// file and a file removed to match the checkpoint are both named to the
/// operator.
fn changed_paths(result: &Value) -> Vec<String> {
    let restored = result
        .get("restored_paths")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("path").and_then(Value::as_str).map(str::to_owned));
    let removed = result
        .get("removed_paths")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.as_str().map(str::to_owned));
    restored.chain(removed).collect()
}

/// The paths the restore left as they stand because another run changed them
/// since this run last wrote them.
fn skipped_paths(result: &Value) -> Vec<String> {
    result
        .get("foreign_paths")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
#[path = "ops_rewind_run_tests.rs"]
mod tests;
