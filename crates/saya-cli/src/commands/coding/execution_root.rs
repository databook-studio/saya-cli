//! Where a job's own tools execute, stated once for the cards that ask about
//! them.
//!
//! A job in a managed checkout runs its shell and its writes there, not in the
//! folder the session was opened in. The directory is recorded by the one place
//! that gives the tools their root (`RootTools::build`), so a card that names it
//! reads the executor's own value — there is no second computation to drift
//! from it. A job working in place has none to state: its folder is the
//! session's, and the card keeps naming that.

use super::NativeCodingJob;
use std::path::Path;
use std::sync::{Arc, OnceLock, Weak};

impl NativeCodingJob {
    /// Records the directory this job's tools execute in. Only a managed
    /// checkout is recorded; the first value stands.
    pub(crate) fn note_executes_in(&self, root: &Path) {
        if self.application.is_in_place() {
            return;
        }
        let _ = self.executes_in.set(root.display().to_string());
    }

    /// The managed checkout this job's tools execute in, once its tools have
    /// been composed over one.
    pub(crate) fn executes_in(&self) -> Option<String> {
        self.executes_in.get().cloned()
    }
}

/// A handle an operator is built with before its job exists, bound to the job
/// once it does. Weak: the job owns its operator, so a strong handle would be
/// a cycle.
#[derive(Clone, Default)]
pub(crate) struct JobSlot(Arc<OnceLock<Weak<NativeCodingJob>>>);

impl JobSlot {
    /// Binds the slot to its job. The first binding stands.
    pub(crate) fn bind(&self, job: &Arc<NativeCodingJob>) {
        let _ = self.0.set(Arc::downgrade(job));
    }

    /// The checkout the bound job executes in, when it has one.
    pub(crate) fn checkout(&self) -> Option<String> {
        self.0.get()?.upgrade()?.executes_in()
    }
}
