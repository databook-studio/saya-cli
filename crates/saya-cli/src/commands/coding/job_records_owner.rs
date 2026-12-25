//! Two facts kept beside a writing worker's job, each a small file in the job's
//! records: the job of the chat it works for, and that its changes have not
//! been applied. A delete of the chat reads them; nothing else does.

use super::is_one_name;
use crate::commands::coding::job_scan;
use saya_types::JobId;
use std::{fs, io, path::Path};

const OWNER: &str = "owner-job";
const UNAPPLIED: &str = "unapplied";
/// States that `writer` works for the chat whose job is `owner`.
pub(crate) fn record_owner(state_root: &Path, writer: &JobId, owner: &JobId) -> io::Result<()> {
    fs::write(state_root.join(writer.as_str()).join(OWNER), owner.as_str())
}

/// States whether `job` holds changes nobody has applied.
pub(crate) fn set_unapplied(state_root: &Path, job: &JobId, unapplied: bool) -> io::Result<()> {
    let path = state_root.join(job.as_str()).join(UNAPPLIED);
    if unapplied {
        return fs::write(path, "");
    }
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub(crate) fn unapplied(state_root: &Path, job: &JobId) -> bool {
    state_root.join(job.as_str()).join(UNAPPLIED).exists()
}

/// The job `writer` works for, when it states one.
pub(crate) fn owner_of(state_root: &Path, writer: &JobId) -> Option<String> {
    fs::read_to_string(state_root.join(writer.as_str()).join(OWNER)).ok()
}

/// The jobs of the writing workers of the chat whose job is `owner`, among the
/// folders one look reaches.
pub(crate) fn writers_of(state_root: &Path, owner: &JobId) -> Vec<JobId> {
    let mut writers = Vec::new();
    job_scan::each(state_root, |name| {
        if is_one_name(name)
            && let Ok(writer) = JobId::parse(name)
            && owner_of(state_root, &writer).as_deref() == Some(owner.as_str())
        {
            writers.push(writer);
        }
        true
    });
    writers.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    writers
}
