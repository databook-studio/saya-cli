//! A point where a session operation can be held part-way, so a test can ask
//! about the session while the operation provably runs. The process states none.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

/// What is held, and how often an operation has arrived at a hold.
#[derive(Default)]
pub(crate) struct Holds {
    /// An operation that restates the run: compaction, `/clear`, a model switch.
    pub(crate) line: AtomicBool,
    /// The write of the session record.
    pub(crate) save: AtomicBool,
    pub(crate) reached: AtomicUsize,
}

impl Holds {
    /// Waits for as long as `held` is set.
    pub(super) async fn at(&self, held: &AtomicBool) {
        if !held.load(Ordering::Acquire) {
            return;
        }
        self.reached.fetch_add(1, Ordering::AcqRel);
        while held.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}
