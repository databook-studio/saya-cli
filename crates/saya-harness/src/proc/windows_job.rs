//! Windows job objects: process-lifetime containment for a spawned tree.
//!
//! This is NOT a sandbox. A job object only ties the lifetime of a process
//! tree to one handle: terminating the job, or closing its last handle, kills
//! every process in it, and the job forbids breakaway so a descendant cannot
//! leave it. It restricts nothing a process may read, write, or reach.
//!
//! Each spawned child is assigned right after `spawn`. A descendant created
//! in the instant before the assignment is not a member; the `taskkill /T`
//! path remains the fallback whenever a job cannot be created, assigned, or
//! terminated, so containment is never weaker than before.

use std::{
    collections::BTreeMap,
    io,
    os::windows::io::AsRawHandle as _,
    process::Child,
    ptr,
    sync::{Mutex, MutexGuard},
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    },
};

/// Live jobs held at once. Jobs are released when a run is reaped or swept,
/// so the cap only bounds a leak; past it a child is simply not adopted and
/// the `taskkill` path covers it.
const MAX_JOBS: usize = 1024;
/// Exit code every terminated member reports.
const TERMINATED_EXIT_CODE: u32 = 1;

/// An owned job-object handle, closed exactly once on drop. Closing the last
/// handle kills every member (`KILL_ON_JOB_CLOSE`).
struct Job(HANDLE);

// SAFETY: a job handle is a kernel object reference with no thread affinity;
// every call on it is thread-safe, and `Job` is its only owner.
unsafe impl Send for Job {}

impl Job {
    /// A new anonymous job that kills its members when closed and allows no
    /// breakaway.
    fn create() -> io::Result<Self> {
        Self::with_memory(None)
    }

    /// The same, where the one member may commit no more than `memory` bytes
    /// and start no other.
    fn with_memory(memory: Option<usize>) -> io::Result<Self> {
        // SAFETY: null attributes and name are documented as valid and create
        // an unnamed job with default security.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // From here the wrapper owns the handle, so every early return closes it.
        let job = Self(handle);
        // SAFETY: the struct is plain data and all-zero is its documented
        // initial state; only the limit flags are set.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if let Some(bytes) = memory {
            info.BasicLimitInformation.LimitFlags |=
                JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            info.BasicLimitInformation.ActiveProcessLimit = 1;
            info.ProcessMemoryLimit = bytes;
        }
        // SAFETY: `job.0` is a live job handle and the pointer and size
        // describe `info`, which outlives the call.
        let set = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    fn assign(&self, child: &Child) -> io::Result<()> {
        // SAFETY: both handles are live: the job is owned by `self` and the
        // process handle is borrowed from `child` for the call.
        let ok = unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn terminate(&self) -> io::Result<()> {
        // SAFETY: `self.0` is a live job handle owned by `self`.
        let ok = unsafe { TerminateJobObject(self.0, TERMINATED_EXIT_CODE) };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle is valid, owned, and closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The jobs of running children, keyed by child pid.
static JOBS: Mutex<BTreeMap<u32, Job>> = Mutex::new(BTreeMap::new());

fn jobs() -> MutexGuard<'static, BTreeMap<u32, Job>> {
    JOBS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Puts a freshly spawned child in its own job and records it. Any failure
/// leaves the child unadopted, which is the pre-job behaviour.
pub(crate) fn adopt(child: &Child) -> bool {
    adopt_with(child, |job, child| job.assign(child))
}

/// `adopt` for a child held to `memory` bytes and to starting no process.
pub(crate) fn adopt_alone(child: &Child, memory: usize) -> bool {
    if jobs().len() >= MAX_JOBS {
        return false;
    }
    let Ok(job) = Job::with_memory(Some(memory)) else {
        return false;
    };
    if job.assign(child).is_err() {
        return false;
    }
    jobs().insert(child.id(), job);
    true
}

/// `adopt` with the assignment step injectable, so the failure path is testable.
fn adopt_with(child: &Child, assign: impl FnOnce(&Job, &Child) -> io::Result<()>) -> bool {
    if jobs().len() >= MAX_JOBS {
        return false;
    }
    let Ok(job) = Job::create() else {
        return false;
    };
    if assign(&job, child).is_err() {
        return false; // the job drops here and closes its handle
    }
    jobs().insert(child.id(), job);
    true
}

/// Terminates the tree of `pid` through its job; `fallback` (the `taskkill`
/// path) runs when the child has no job or terminating it fails. The job is
/// released either way.
pub(crate) fn kill_tree(pid: u32, fallback: impl FnOnce(u32) -> io::Result<()>) -> io::Result<()> {
    let job = jobs().remove(&pid);
    match job {
        Some(job) if job.terminate().is_ok() => Ok(()),
        _ => fallback(pid),
    }
}

/// Releases the job of a reaped child. Closing it kills any member that
/// outlived its parent, so nothing is left running after the run ends.
pub(crate) fn release(pid: u32) {
    drop(jobs().remove(&pid));
}

#[cfg(test)]
mod tests;
