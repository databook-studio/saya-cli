//! The job records that go with a deleted chat: its own run's, and its writing
//! workers'. Decided from what the records state, before anything is removed.

use super::DeleteOutcome;
use crate::commands::coding::job_records::{self, owner};
use saya_types::JobId;
use std::path::Path;

/// Whether a worker of the chat whose job is `job` holds changes nobody applied.
pub(crate) fn unapplied_worker(jobs_root: &Path, job: &JobId) -> bool {
    owner::writers_of(jobs_root, job)
        .iter()
        .any(|writer| owner::unapplied(jobs_root, writer))
}

/// The workers' jobs `writers` that go with a chat, or the refusal: a worker
/// still running, or one holding changes nobody applied.
pub(super) fn workers(
    jobs_root: &Path,
    writers: Vec<JobId>,
    force: bool,
) -> Result<Vec<JobId>, DeleteOutcome> {
    let mut removable = Vec::new();
    for writer in writers {
        if job_records::facts(jobs_root, &writer).lease_held {
            return Err(DeleteOutcome::LiveRun {
                job: writer.as_str().to_owned(),
            });
        }
        if owner::unapplied(jobs_root, &writer) && !force {
            return Err(DeleteOutcome::UnappliedChanges {
                job: writer.as_str().to_owned(),
            });
        }
        removable.push(writer);
    }
    Ok(removable)
}
