//! One look through every job folder. A state folder grows without bound, so
//! a look takes them all as they come, keeping only what the caller asks for,
//! and says when time ran out before the end.

use std::path::Path;
use std::time::{Duration, Instant};

/// The longest one look takes.
const LOOK_LIMIT: Duration = Duration::from_secs(20);

#[cfg(test)]
thread_local! {
    static LIMIT: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

fn limit() -> Duration {
    #[cfg(test)]
    if let Some(limit) = LIMIT.get() {
        return limit;
    }
    LOOK_LIMIT
}

/// Runs `look` with a limit of its own, on this thread.
#[cfg(test)]
pub(crate) fn limited<T>(to: Duration, look: impl FnOnce() -> T) -> T {
    let before = LIMIT.replace(Some(to));
    let out = look();
    LIMIT.set(before);
    out
}

/// Hands `visit` the name of each job folder under `jobs_root`, until it says
/// it can keep no more. Whether every folder was looked at.
pub(crate) fn each(jobs_root: &Path, mut visit: impl FnMut(&str) -> bool) -> bool {
    let entries = match std::fs::read_dir(jobs_root) {
        Ok(entries) => entries,
        Err(error) => return error.kind() == std::io::ErrorKind::NotFound,
    };
    let started = Instant::now();
    let limit = limit();
    for entry in entries {
        let Ok(entry) = entry else {
            return false;
        };
        if started.elapsed() >= limit {
            return false;
        }
        if let Some(name) = entry.file_name().to_str()
            && !name.starts_with('.')
            && !visit(name)
        {
            return false;
        }
    }
    true
}
