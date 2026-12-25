//! What the registry keeps about the writing helpers among its rows: the job
//! each one runs as, the token that stops it, and what it changed in its own
//! checkout once it ended. A reading helper has no entry here.

use super::{BackgroundHelpers, Inner, Place, Row};
use saya_agent::CancellationToken;
use saya_types::{AgentId, JobId};

/// The most changed paths a result or a note names; the count is always whole.
pub(crate) const MAX_LISTED_PATHS: usize = 20;
/// The most writers remembered: the cap on helpers running at once bounds the
/// live ones, so this only ever bounds the finished ones.
const MAX_WRITERS: usize = 64;

/// `1 file`, `3 files`: the count the panel row, the notice and the result say.
pub(crate) fn file_count(files: usize) -> String {
    format!("{files} file{}", if files == 1 { "" } else { "s" })
}

/// What a writing helper changed in its own checkout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    pub(crate) files: usize,
    /// The first [`MAX_LISTED_PATHS`] paths, as the checkout reports them.
    pub(crate) paths: Vec<String>,
    /// Where the helper's checkout is, once it could be read.
    pub(crate) checkout: Option<String>,
}

/// What a writing helper's job gives the registry: the job, the token that
/// stops it and the application that owns it.
pub(crate) struct WriterParts {
    pub(crate) job: JobId,
    pub(crate) token: CancellationToken,
    pub(crate) application: std::sync::Arc<crate::commands::coding::CodingApplication>,
}

/// One writing helper as the registry keeps it.
pub(super) struct Writer {
    pub(super) id: AgentId,
    pub(super) job: JobId,
    pub(super) token: CancellationToken,
    /// The application the writer's job was made in: the one that owns the job,
    /// so the one its changes are reviewed and applied through.
    pub(super) application: std::sync::Arc<crate::commands::coding::CodingApplication>,
    pub(super) changes: Option<Changes>,
    /// Its changes have not yet been listed at the session's end.
    kept: bool,
}

/// One unapplied checkout the session's end lists.
pub(crate) struct Kept {
    pub(crate) agent: AgentId,
    pub(crate) job: JobId,
    pub(crate) changes: Changes,
}

impl Inner {
    /// How many files a finished writer left changed in its own checkout, when
    /// it left any.
    pub(super) fn written_files(&self, id: &AgentId) -> Option<usize> {
        self.writers
            .iter()
            .find(|writer| &writer.id == id)
            .and_then(|writer| writer.changes.as_ref())
            .map(|changes| changes.files)
            .filter(|files| *files > 0)
    }
}

impl BackgroundHelpers {
    /// Records the helper a place was taken for as a writer: its row has no
    /// child control, because it runs as a job of its own whose `token` stops
    /// it.
    pub(crate) fn register_writer(
        &self,
        mut place: Place<'_>,
        id: AgentId,
        kind: String,
        description: String,
        parts: WriterParts,
    ) {
        let WriterParts {
            job,
            token,
            application,
        } = parts;
        let mut inner = self.lock();
        place.commit(&mut inner);
        inner
            .rows
            .push(Row::new(id.clone(), kind, description, None));
        inner.writers.push(Writer {
            id,
            job,
            token,
            application,
            changes: None,
            kept: false,
        });
        if inner.writers.len() > MAX_WRITERS {
            let excess = inner.writers.len() - MAX_WRITERS;
            let mut drop = excess;
            inner.writers.retain(|writer| {
                let removable = drop > 0 && !writer.kept && writer.changes.is_some();
                if removable {
                    drop -= 1;
                }
                !removable
            });
        }
    }

    /// States what a writer changed, once it ended. A writer that changed
    /// nothing is not kept: there is nothing to list.
    pub(crate) fn set_changes(&self, id: &AgentId, changes: Changes) {
        if let Some(writer) = self.lock().writers.iter_mut().find(|w| &w.id == id) {
            // What a delete of the chat reads: changes nobody applied.
            let _ = crate::commands::coding::job_records::owner::set_unapplied(
                writer.application.state_root(),
                &writer.job,
                changes.files > 0,
            );
            writer.kept = changes.files > 0;
            writer.changes = Some(changes);
        }
    }

    /// What the writing helper `id` changed, once it ended.
    pub(crate) fn changes_of(&self, id: &AgentId) -> Option<Changes> {
        let inner = self.lock();
        inner
            .writers
            .iter()
            .find(|writer| &writer.id == id)?
            .changes
            .clone()
    }

    /// The job the writing helper `id` runs as: where its checkout is reviewed
    /// and applied from, and what a test finds its checkout by while it runs.
    pub(crate) fn writer_job(&self, id: &AgentId) -> Option<JobId> {
        let inner = self.lock();
        let writer = inner.writers.iter().find(|writer| &writer.id == id)?;
        Some(writer.job.clone())
    }

    /// The application that owns writing helper `id`'s job.
    pub(crate) fn writer_application(
        &self,
        id: &AgentId,
    ) -> Option<std::sync::Arc<crate::commands::coding::CodingApplication>> {
        let inner = self.lock();
        let writer = inner.writers.iter().find(|writer| &writer.id == id)?;
        Some(std::sync::Arc::clone(&writer.application))
    }

    /// The checkouts still holding changes nobody was told about at the end,
    /// each returned once.
    pub(crate) fn take_kept(&self) -> Vec<Kept> {
        let mut inner = self.lock();
        inner
            .writers
            .iter_mut()
            .filter(|writer| writer.kept)
            .filter_map(|writer| {
                writer.kept = false;
                Some(Kept {
                    agent: writer.id.clone(),
                    job: writer.job.clone(),
                    changes: writer.changes.clone()?,
                })
            })
            .collect()
    }
}
