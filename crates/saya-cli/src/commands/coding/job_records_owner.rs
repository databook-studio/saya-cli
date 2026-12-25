//! Two facts kept beside a writing worker's job, each a small file in the job's
//! records: the job of the chat it works for, and that its changes have not
//! been applied. A delete of the chat reads them; nothing else does.

use super::is_one_name;
use saya_types::JobId;
use std::{fs, io, path::Path};

const OWNER: &str = "owner-job";
const UNAPPLIED: &str = "unapplied";
/// The most job directories one look reads.
const MAX_JOBS: usize = 4096;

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

/// The jobs of the writing workers of the chat whose job is `owner`.
pub(crate) fn writers_of(state_root: &Path, owner: &JobId) -> Vec<JobId> {
    let Ok(entries) = fs::read_dir(state_root) else {
        return Vec::new();
    };
    let mut writers: Vec<JobId> = entries
        .filter_map(Result::ok)
        .take(MAX_JOBS)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if name.starts_with('.') || !is_one_name(&name) {
                return None;
            }
            let stated = fs::read_to_string(entry.path().join(OWNER)).ok()?;
            (stated == owner.as_str()).then(|| JobId::parse(&name).ok())?
        })
        .collect();
    writers.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    writers
}
