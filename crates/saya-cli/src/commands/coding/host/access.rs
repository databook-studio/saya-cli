//! The accessors a composed host answers: its root, its state, its store and the
//! snapshot ids it already holds.

use super::CodingApplication;
use super::CodingError;
use crate::agent::tools::consent::Operator;
use saya_harness::coding::{git::GitRepository, local::LocalRoot};
use saya_store::SqliteStateStore;
use std::{path::Path, sync::Arc};

impl CodingApplication {
    /// The canonical root this application works over: a Git working tree or
    /// an in-place folder.
    pub fn root_path(&self) -> &Path {
        self.root.path()
    }
    /// Whether this application works in place over a plain folder.
    pub fn is_in_place(&self) -> bool {
        self.root.local().is_some()
    }
    /// The private state root this application's runs record under, and where
    /// an in-place folder's lease is looked for.
    pub(crate) fn state_root(&self) -> &Path {
        &self.state_root
    }
    /// The root mode this application opened over, as the result and status
    /// surfaces state it.
    pub fn root_mode_name(&self) -> &'static str {
        if self.is_in_place() {
            "in_place"
        } else {
            "managed"
        }
    }
    /// The Git repository behind a Git-mode root, or the typed refusal naming
    /// the operation that needs one.
    pub(crate) fn git_repository(
        &self,
        operation: &'static str,
    ) -> Result<&GitRepository, CodingError> {
        self.root
            .git()
            .ok_or_else(|| CodingError::needs_git(CodingError::InPlaceRequiresGit { operation }))
    }
    pub(crate) fn local_root(&self) -> Option<&LocalRoot> {
        self.root.local()
    }
    pub fn with_personal_instruction_dir(
        mut self: Arc<Self>,
        path: Option<&Path>,
    ) -> Result<Arc<Self>, CodingError> {
        let application = Arc::get_mut(&mut self).ok_or_else(|| {
            CodingError::owner(std::io::Error::other(
                "personal instruction path must be selected before host publication",
            ))
        })?;
        application.personal_instruction_dir = path.map(Path::to_path_buf);
        Ok(self)
    }
    /// Attaches the operator that answers an egressing call — a `shell` run
    /// outside the sandbox, or a `web_fetch`. A shared host keeps the operator
    /// unset rather than mutating under another owner: the failure is
    /// fail-closed, and such a call is denied unasked.
    pub(crate) fn with_operator(mut self: Arc<Self>, operator: Arc<dyn Operator>) -> Arc<Self> {
        if let Some(application) = Arc::get_mut(&mut self) {
            application.operator = Some(operator);
        }
        self
    }
    pub fn store(&self) -> &SqliteStateStore {
        &self.store
    }
    /// Whether the artifacts root already holds a snapshot under `id`: a job id
    /// a run has taken. A session that opens a run again — a resumed session's
    /// next process — would otherwise be refused by the artifacts root for
    /// naming the snapshot the run before it wrote.
    pub(crate) fn snapshot_taken(&self, id: &str) -> bool {
        let Ok(id) = saya_types::SnapshotId::parse(id) else {
            // An id the snapshot grammar refuses is `create`'s to refuse, with
            // its own error: this method only reports what is already there.
            return false;
        };
        // Anything but "no snapshot under that id" is treated as taken: a
        // second run under the same id is the failure worth avoiding, and an
        // unreadable snapshot is not evidence that the id is free.
        !matches!(
            self.artifacts.read_snapshot(&id),
            Err(saya_harness::coding::snapshot::SnapshotError::SnapshotNotFound)
        )
    }
}
