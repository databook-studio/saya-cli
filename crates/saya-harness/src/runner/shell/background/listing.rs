//! The runs a surface lists, reads and stops: the registry's view of what it
//! holds and of the ended runs it released lately.

use std::sync::Arc;

use super::{BackgroundRun, BackgroundRuns, MAX_RECENT_RUNS, RunOutput, RunStatus, RunView};
use crate::runner::shell::WorkspaceShell;

impl WorkspaceShell {
    /// The runs this shell holds and the ones it released lately, newest
    /// first: for a surface that lists them.
    pub fn background_view(&self) -> Vec<RunView> {
        self.background.view()
    }

    /// A run's output from `offset`, at most `limit` bytes, without taking
    /// anything from the model's own read. `None` for a run this shell neither
    /// holds nor lately released.
    pub fn background_output(&self, id: u64, offset: u64, limit: usize) -> Option<RunOutput> {
        self.background.output(id, offset, limit)
    }

    /// Kills a run at a surface's word, as `shell_kill` does, and returns how
    /// it stands. `None` for a run this shell neither holds nor lately
    /// released.
    pub fn stop_background(&self, id: u64) -> Option<RunStatus> {
        self.background.stop(id)
    }

    /// The registry itself, for a surface that reads it without the shell.
    pub fn background_registry(&self) -> Arc<BackgroundRuns> {
        Arc::clone(&self.background)
    }
}

impl BackgroundRuns {
    /// Frees `id`'s slot. The run stays listed, with its output, among the
    /// most recent ended ones.
    pub(super) fn release(&self, id: u64) {
        let mut registry = self.lock();
        if let Some(run) = registry.runs.remove(&id) {
            registry.recent.push_back(run);
            while registry.recent.len() > MAX_RECENT_RUNS {
                registry.recent.pop_front();
            }
        }
    }

    /// Looks `id` up among the held runs and the lately released ones.
    fn find(&self, id: u64) -> Option<Arc<BackgroundRun>> {
        let registry = self.lock();
        registry
            .runs
            .get(&id)
            .or_else(|| registry.recent.iter().find(|run| run.id() == id))
            .cloned()
    }

    /// Every run a surface may list, newest first.
    pub fn view(&self) -> Vec<RunView> {
        let mut rows: Vec<RunView> = {
            let registry = self.lock();
            registry
                .runs
                .values()
                .chain(registry.recent.iter())
                .cloned()
                .collect::<Vec<_>>()
        }
        .iter()
        .map(|run| run.view())
        .collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.id));
        rows
    }

    /// One run's output from `offset`: see [`WorkspaceShell::background_output`].
    pub fn output(&self, id: u64, offset: u64, limit: usize) -> Option<RunOutput> {
        self.find(id).map(|run| run.output(offset, limit))
    }

    /// Kills one run at a surface's word and returns how it stands.
    pub fn stop(&self, id: u64) -> Option<RunStatus> {
        let run = self.find(id)?;
        run.poll_exit();
        run.terminate(RunStatus::Killed);
        let status = run.view().status;
        self.release(id);
        Some(status)
    }
}
