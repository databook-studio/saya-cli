//! The liveness facts this process holds and no store row does.
//!
//! The store's coding tables are durable facts: an epoch, a lease file's
//! existence, a job's state. None of them says whether a run is executing or
//! between its turns right now, and that is the one fact an outside writer must
//! respect, because a live run numbers its own events from memory and the store
//! refuses any append that does not take the number it is about to take.
//!
//! The runs this process holds open are kept here; the folders it leases are
//! [`super::lease_registry`]'s. A verb asks both read-only, before it asks a
//! human or appends anything.

use std::{
    collections::BTreeSet,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

/// The job ids whose root run is open in this process.
static OPEN_RUNS: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(|| Mutex::new(BTreeSet::new()));

fn lock_runs() -> MutexGuard<'static, BTreeSet<String>> {
    OPEN_RUNS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Records that `job`'s root run opened: its composition and its own event
/// numbering are held until the run closes.
pub(super) fn run_opened(job: &str) {
    lock_runs().insert(job.to_owned());
}

/// Records that `job`'s root run closed.
pub(super) fn run_closed(job: &str) {
    lock_runs().remove(job);
}

/// Whether `job`'s root run is open in this process right now.
pub(super) fn run_is_open(job: &str) -> bool {
    lock_runs().contains(job)
}
