//! The one-live-job lease over an in-place root.
//!
//! An in-place job writes the user's own folder, so two unrelated live jobs over
//! the same root would interleave edits and before-images. The lease is a
//! non-blocking `flock` on a private per-root lock file, held by the job for
//! its lifetime; the descriptor is close-on-exec, so a child forked while the
//! lock was held keeps it only until it execs. Read verbs never take it.
//!
//! Two kinds of run are admitted beside a holder of this process, as
//! dependents ([`super::lease_registry`]): a job the holding session opened
//! over the same folder, and the run of another chat session. A dependent holds
//! no second descriptor; releasing it closes nothing, and the lock is handed to
//! it when the holder ends. Another process is always refused.

use std::path::Path;
use std::sync::{Arc, Mutex};

use saya_harness::coding::local::JobBaseline;
use saya_harness::coding::local::before_image::BeforeImageStore;

use super::lease_registry::{self, Claim, LeaseKind};
use super::{CodingError, CodingJobRequest, JobOrigin};

/// One job's lease slot: the lease while the job holds or is admitted beside
/// one, empty once it has given the folder up. An `Arc` so the process's
/// lease registry can hand the folder's lock into it without closing it.
pub(crate) type LeaseCell = Arc<Mutex<Option<InPlaceLease>>>;

/// The open, locked lock file: closing it releases the lock.
#[cfg(unix)]
pub(super) type LockHandle = std::os::fd::OwnedFd;
#[cfg(windows)]
pub(super) type LockHandle = std::fs::File;
#[cfg(all(not(unix), not(windows)))]
pub(super) type LockHandle = std::convert::Infallible;

/// The root lease a job takes, when `take` asks for one and the job works in
/// place. It is taken before anything about the job is recorded, so a refusal
/// leaves nothing behind.
///
/// The lease names the `parent` session the surface stated, else the job
/// itself; a job opened by a session's own run shares the folder with the other
/// sessions of this process.
pub(super) fn take_lease(
    take: bool,
    plan: &JobBaseline,
    state_root: &Path,
    request: &CodingJobRequest,
    parent: Option<&str>,
) -> Result<Option<LeaseCell>, CodingError> {
    let JobBaseline::InPlace(baseline) = plan else {
        return Ok(None);
    };
    if !take {
        return Ok(None);
    }
    let job = request.job_id().as_str();
    let claim = Claim {
        name: parent.unwrap_or(job),
        parent,
        kind: match request.origin() {
            JobOrigin::Session => LeaseKind::Session,
            JobOrigin::Cli => LeaseKind::Job,
        },
        job,
    };
    let cell = InPlaceLease::admit(state_root, baseline.repository_id().as_str(), &claim)?;
    // Said for the job itself, holder of the folder or not: deleting a chat
    // asks whether its own job runs, not whether the folder is in use.
    let live = super::job_live::hold(state_root, job)?;
    if let Some(lease) = cell
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()
    {
        lease.live = Some(live);
    }
    Ok(Some(cell))
}

/// The before-image store an in-place job records its edits in, for edit-time
/// recovery. A managed baseline needs none.
pub(super) fn before_images(
    plan: &JobBaseline,
    records: &Path,
) -> Result<Option<Arc<BeforeImageStore>>, CodingError> {
    match plan {
        JobBaseline::InPlace(_) => {
            let store = BeforeImageStore::open(records).map_err(CodingError::owner)?;
            Ok(Some(Arc::new(store)))
        }
        JobBaseline::Git(_) => Ok(None),
    }
}

/// One held in-place root lease. Dropping it gives the lock to the next run
/// admitted beside it, or releases it — unless it is such a dependent's, whose
/// own drop closes nothing.
pub(crate) struct InPlaceLease {
    /// The root this lease is over, so the process-local record of what it
    /// holds names the same folder the lock file does.
    root_id: String,
    /// Whether this lease is the one that holds the lock. A dependent's is not:
    /// the holder keeps the folder until it ends.
    holds_lock: bool,
    _lock: Option<LockHandle>,
    /// The job's own liveness, for as long as it has a lease.
    pub(super) live: Option<std::fs::File>,
}

impl Drop for InPlaceLease {
    fn drop(&mut self) {
        if self.holds_lock {
            lease_registry::give_up(&self.root_id, self._lock.take());
        }
    }
}

impl InPlaceLease {
    /// Whether this lease is a dependent's: admitted beside a holder, holding
    /// no descriptor of its own.
    pub(super) fn is_dependent(&self) -> bool {
        !self.holds_lock
    }

    /// The lock's descriptor, for a test that holds a copy of it the way a
    /// child forked by another thread inherits one until it execs.
    #[cfg(all(test, unix))]
    pub(crate) fn lock_fd(&self) -> Option<std::os::fd::RawFd> {
        use std::os::fd::AsRawFd;
        self._lock.as_ref().map(AsRawFd::as_raw_fd)
    }

    /// The lease a dependent holds once the lock is handed to it.
    pub(super) fn holder(root_id: &str, lock: LockHandle) -> Self {
        Self {
            root_id: root_id.to_owned(),
            holds_lock: true,
            _lock: Some(lock),
            live: None,
        }
    }

    /// One dependent lease: admitted beside the holder, holding no lock and
    /// releasing nothing.
    pub(super) fn dependent(root_id: &str) -> Self {
        Self {
            root_id: root_id.to_owned(),
            holds_lock: false,
            _lock: None,
            live: None,
        }
    }
}

impl InPlaceLease {
    /// Takes the lease for `root_id` under `<state_root>/inplace-leases/` for a
    /// job, naming `owner`.
    #[cfg(all(test, unix))]
    pub(crate) fn acquire(
        state_root: &Path,
        root_id: &str,
        owner: &str,
        parent: Option<&str>,
        job_id: &str,
    ) -> Result<LeaseCell, CodingError> {
        let claim = Claim {
            name: owner,
            parent,
            kind: LeaseKind::Job,
            job: job_id,
        };
        Self::admit(state_root, root_id, &claim)
    }

    /// Takes the lease, or admits `claim` beside this process's holder of it.
    /// Anything else gets [`CodingError::InPlaceRootBusy`]: see
    /// [`lease_registry::claim`].
    pub(super) fn admit(
        state_root: &Path,
        root_id: &str,
        claim: &Claim<'_>,
    ) -> Result<LeaseCell, CodingError> {
        lease_registry::claim(root_id, claim, || Self::lock(state_root, root_id))
    }

    /// The lock itself.
    fn lock(state_root: &Path, root_id: &str) -> Result<Self, CodingError> {
        #[cfg(unix)]
        {
            use std::fs::OpenOptions;
            use std::os::fd::AsRawFd;
            use std::os::unix::fs::OpenOptionsExt;

            let directory = super::host::private_directory(&state_root.join("inplace-leases"))?;
            let path = directory.join(format!("{root_id}.lock"));
            let mut options = OpenOptions::new();
            options.read(true).write(true).create(true);
            options
                .mode(0o600)
                .custom_flags(libc::O_CLOEXEC | libc::O_NOFOLLOW);
            let file = options.open(&path).map_err(CodingError::owner)?;
            // SAFETY: `file` owns a valid descriptor for the duration of the call.
            let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if locked != 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() == std::io::ErrorKind::WouldBlock {
                    return Err(CodingError::InPlaceRootBusy);
                }
                return Err(CodingError::owner(error));
            }
            Ok(Self::holder(root_id, file.into()))
        }
        #[cfg(windows)]
        {
            use std::fs::TryLockError;
            use std::os::windows::fs::OpenOptionsExt as _;

            const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
            let directory = super::host::private_directory(&state_root.join("inplace-leases"))?;
            let path = directory.join(format!("{root_id}.lock"));
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&path)
                .map_err(CodingError::owner)?;
            // Windows byte-range locks are owned by the handle, so a second
            // live job over the same root gets the same busy refusal as the
            // unix `flock`. A reparse point in the lock file's place is
            // refused rather than locked.
            if saya_harness::workspace::windows_identity::is_reparse_point(&file)
                .map_err(CodingError::owner)?
            {
                return Err(CodingError::StateDirectory);
            }
            match file.try_lock() {
                Ok(()) => Ok(Self::holder(root_id, file)),
                Err(TryLockError::WouldBlock) => Err(CodingError::InPlaceRootBusy),
                Err(TryLockError::Error(error)) => Err(CodingError::owner(error)),
            }
        }
        #[cfg(all(not(unix), not(windows)))]
        {
            let _ = (state_root, root_id);
            Err(CodingError::owner(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "this host cannot lock an in-place folder",
            )))
        }
    }
}

/// How long a read rides out a lock this process has just released: a child
/// forked while the lock was held keeps an inherited copy of the descriptor
/// until it execs, so the kernel can report the lock held for a few
/// milliseconds after its owner finished.
#[cfg(unix)]
const RELEASE_HANDOFF_WAIT: std::time::Duration = std::time::Duration::from_millis(250);
/// How often the read asks again while it rides out that window.
#[cfg(unix)]
const RELEASE_POLL: std::time::Duration = std::time::Duration::from_millis(2);

/// Whether `root_id`'s lease is held by a live owner, read-only: one
/// non-blocking attempt to take it, given straight back. Nothing is written and
/// no owner is displaced — the attempt is how the operating system is asked
/// whether the lock is held. A lock file no process holds, a dead owner's, and a
/// missing one both read as free, so an ended run keeps today's recovery
/// behaviour.
///
/// A read that follows this process's own release rides out a child's inherited
/// copy of the released descriptor. The wait is bounded; a lock still held at
/// the end of it belongs to a live owner.
pub(crate) fn leased(state_root: &Path, root_id: &str) -> Result<bool, CodingError> {
    #[cfg(unix)]
    {
        if lease_registry::take_release(root_id) {
            let deadline = std::time::Instant::now() + RELEASE_HANDOFF_WAIT;
            loop {
                if !read_lease(state_root, root_id)? {
                    return Ok(false);
                }
                if std::time::Instant::now() >= deadline {
                    return Ok(true);
                }
                std::thread::sleep(RELEASE_POLL);
            }
        }
    }
    read_lease(state_root, root_id)
}

/// One non-blocking read of whether the lock file is held.
fn read_lease(state_root: &Path, root_id: &str) -> Result<bool, CodingError> {
    #[cfg(unix)]
    {
        use std::fs::OpenOptions;
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::OpenOptionsExt;

        let path = state_root
            .join("inplace-leases")
            .join(format!("{root_id}.lock"));
        let mut options = OpenOptions::new();
        // No `create`: a lease file only its owner makes is never written here.
        options
            .read(true)
            .write(true)
            .custom_flags(libc::O_CLOEXEC | libc::O_NOFOLLOW);
        let file = match options.open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(CodingError::owner(error)),
        };
        // SAFETY: `file` owns a valid descriptor for the duration of the call.
        let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if locked == 0 {
            // Taken only to ask the question; dropping `file` gives it back.
            return Ok(false);
        }
        let error = std::io::Error::last_os_error();
        if error.kind() == std::io::ErrorKind::WouldBlock {
            return Ok(true);
        }
        Err(CodingError::owner(error))
    }
    #[cfg(windows)]
    {
        use std::fs::TryLockError;
        use std::os::windows::fs::OpenOptionsExt as _;

        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        let path = state_root
            .join("inplace-leases")
            .join(format!("{root_id}.lock"));
        let file = match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(CodingError::owner(error)),
        };
        match file.try_lock() {
            Ok(()) => Ok(false),
            Err(TryLockError::WouldBlock) => Ok(true),
            Err(TryLockError::Error(error)) => Err(CodingError::owner(error)),
        }
    }
    #[cfg(all(not(unix), not(windows)))]
    {
        let _ = (state_root, root_id);
        Ok(false)
    }
}
