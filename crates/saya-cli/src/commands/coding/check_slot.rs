//! The job's configured check: installed once by the root's tool composition,
//! marked dirty by a committed root edit, and read by the turn's control.

use super::NativeCodingJob;
use saya_agent::CheckResults;

impl NativeCodingJob {
    /// Installs the job's check. The first one stands: a later composition of
    /// the same job keeps the guard state the first built.
    pub(crate) fn install_check(&self, check: CheckResults, root: &std::path::Path) {
        let _ = self.check.set(check);
        let _ = self.check_root.set(root.to_path_buf());
    }

    /// The folder the check runs in, when a check is configured.
    pub(crate) fn check_root(&self) -> Option<&std::path::Path> {
        self.check.get()?;
        self.check_root.get().map(std::path::PathBuf::as_path)
    }

    /// The check a turn's loop polls, when `[job.check]` is configured.
    pub(crate) fn check_results(&self) -> Option<CheckResults> {
        self.check.get().cloned()
    }

    /// A committed root edit: the next safe point owes one check.
    pub(crate) fn note_root_edit(&self) {
        if let Some(check) = self.check.get() {
            check.mark_dirty();
        }
    }
}
