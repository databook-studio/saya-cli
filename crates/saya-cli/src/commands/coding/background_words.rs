//! How the registry says a helper ended: the facts `finish` hands the waiter,
//! and the short elapsed text a notice carries.

use super::BackgroundHelpers;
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
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.owner.lock().live -= 1;
        }
    }
}
