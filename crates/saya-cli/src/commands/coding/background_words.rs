//! How the registry says a helper ended: the facts `finish` hands the waiter,
//! and the short elapsed text a notice carries.

use super::{BackgroundHelpers, Inner};
use saya_types::AgentId;
use std::time::Duration;

/// What `finish` learned about the helper that ended.
pub(crate) struct Finished {
    pub(crate) kind: String,
    pub(crate) elapsed: Duration,
    pub(crate) stopped: bool,
    pub(crate) by_user: bool,
    pub(crate) done: bool,
}

/// `45s`, `1m12s`, `1h02m`: a short elapsed time for a notice.
pub(crate) fn elapsed_text(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m{:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h{:02}m", seconds / 3600, seconds % 3600 / 60),
    }
}

/// A launch's place under the cap. Dropped without `commit`, it gives the
/// place back, so a launch refused later leaves nothing behind.
pub(crate) struct Place<'a> {
    pub(super) owner: &'a BackgroundHelpers,
    pub(super) committed: bool,
    /// The helper id this place claimed, when it claimed one.
    pub(super) id: Option<AgentId>,
}

impl Place<'_> {
    /// The place becomes a row: its id claim ends with it, under the lock the
    /// row is pushed under.
    pub(super) fn commit(&mut self, inner: &mut Inner) {
        self.committed = true;
        if let Some(id) = self.id.take() {
            inner.claimed.retain(|claimed| claimed != &id);
        }
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        if !self.committed {
            let mut inner = self.owner.lock();
            inner.live -= 1;
            if let Some(id) = self.id.take() {
                inner.claimed.retain(|claimed| claimed != &id);
            }
        }
    }
}

/// A foreground helper's claim on its id. Dropped, it frees the id.
pub(crate) struct IdClaim<'a> {
    pub(super) owner: &'a BackgroundHelpers,
    pub(super) id: AgentId,
}

impl Drop for IdClaim<'_> {
    fn drop(&mut self) {
        self.owner
            .lock()
            .claimed
            .retain(|claimed| claimed != &self.id);
    }
}
