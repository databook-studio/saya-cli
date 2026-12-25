//! Whether one job is running, apart from whether its folder is in use. Every
//! run of an in-place job holds a shared lock named after the job; asking for
//! it alone tells whether any run of that job is left, in any process.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::CodingError;

/// A child forked while the lock was held keeps a copy of it until it execs.
const HANDOFF_WAIT: Duration = Duration::from_millis(250);

fn path(state_root: &Path, job: &str) -> PathBuf {
    state_root
        .join("inplace-leases")
        .join(format!("job-{job}.lock"))
}

fn options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    options
}

/// Says that a run of `job` is alive, until the returned file is dropped.
pub(crate) fn hold(state_root: &Path, job: &str) -> Result<File, CodingError> {
    super::host::private_directory(&state_root.join("inplace-leases"))?;
    let file = options()
        .create(true)
        .open(path(state_root, job))
        .map_err(CodingError::owner)?;
    // Only a delete's momentary question can be in the way.
    file.lock_shared().map_err(CodingError::owner)?;
    Ok(file)
}

/// Whether a run of `job` is alive. What cannot be read counts as alive.
pub(super) fn held(state_root: &Path, job: &str) -> bool {
    let file = match options().open(path(state_root, job)) {
        Ok(file) => file,
        Err(error) => return error.kind() != std::io::ErrorKind::NotFound,
    };
    let deadline = Instant::now() + HANDOFF_WAIT;
    loop {
        match file.try_lock() {
            Ok(()) => return false,
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(_) => return true,
        }
    }
}

/// The most lease files looked at for another job's mark.
const MAX_LEASE_FILES: usize = 4096;

/// Whether the folder `job` works in is held by a run that marks no job. That
/// is an earlier version, which cannot say whose run it is, so it may be this
/// job's. Every run that does mark holds its mark while it holds the folder.
pub(super) fn held_unmarked(state_root: &Path, job: &str) -> bool {
    let Some(root) = root_of(state_root, job) else {
        // No in-place root: a managed checkout leases no folder.
        return false;
    };
    if !super::in_place_lease::leased(state_root, &root).unwrap_or(true) {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(state_root.join("inplace-leases")) else {
        return true;
    };
    !entries
        .filter_map(Result::ok)
        .take(MAX_LEASE_FILES)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Some(name.strip_prefix("job-")?.strip_suffix(".lock")?.to_owned())
        })
        .any(|other| {
            root_of(state_root, &other).as_ref() == Some(&root) && held(state_root, &other)
        })
}

/// The id of the in-place root `job` records, if it works in place.
fn root_of(state_root: &Path, job: &str) -> Option<String> {
    let record = state_root.join(job).join("inplace-root.json");
    let record = super::root_checkout::InPlaceRootRecord::read(&record).ok()?;
    Some(record.root_id().as_str().to_owned())
}

/// Removes the file of a job whose records are gone.
pub(super) fn forget(state_root: &Path, job: &str) {
    let _ = std::fs::remove_file(path(state_root, job));
}
