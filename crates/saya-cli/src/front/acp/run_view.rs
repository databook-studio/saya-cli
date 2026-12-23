//! What a request may read of the session's run while an operation holds it.
//!
//! A compaction, `/clear` and a model switch hold the run for their whole
//! length, and a host keeps asking (the jobs pane polls). These reads therefore
//! never touch the run: they take what was shared when the run was last bound.

use std::sync::Arc;

use saya_harness::runner::BackgroundRuns;
use serde_json::{Value, json};

use super::session::Session;
use crate::chat::FolderAccess;
use crate::commands::coding::{NativeCodingJob, SessionHandles};
use crate::interactive::session::line_chat::Line;
use crate::mcp::client::McpTools;

/// The run's shared parts. None of them keeps the run, or its lease, alive.
#[derive(Default)]
pub(super) struct RunView {
    handles: Option<Arc<SessionHandles>>,
    grants: Option<saya_agent::SessionGrants>,
    access: Option<Value>,
}

impl RunView {
    fn of(line: &Line) -> Self {
        Self {
            handles: line.run_job().map(|job| job.handles_arc()),
            grants: line.session_grants(),
            access: line.folder_access().map(|access| match access {
                FolderAccess::Writable => json!({"access": "writable"}),
                FolderAccess::ReadOnly(reason) => {
                    json!({"access": "read-only", "reason": reason})
                }
                FolderAccess::NoWorkspace(reason) => {
                    json!({"access": "none", "reason": reason})
                }
            }),
        }
    }
}

/// Why a request that needs the run itself cannot be served now.
pub(super) const RUN_HELD: &str =
    "the session is compacting or changing its model: ask again when it has finished";

impl Session {
    /// Shares the parts of the run the session is on now.
    pub(super) fn share_run(&self) {
        let view = RunView::of(&self.line.borrow());
        *self.run.borrow_mut() = view;
    }

    pub(super) fn handles(&self) -> Option<Arc<SessionHandles>> {
        self.run.borrow().handles.clone()
    }

    /// The registry of the run's background commands, once the run's shell is
    /// composed (a shell composes with the run's first turn).
    pub(super) fn job_runs(&self) -> Option<Arc<BackgroundRuns>> {
        self.handles().and_then(|handles| handles.runs())
    }

    pub(super) fn mcp(&self) -> Option<Arc<McpTools>> {
        self.handles().and_then(|handles| handles.mcp())
    }

    /// The grants the run's operator holds for this session: what the person
    /// answered "for this session" to. A compaction replaces the run and its
    /// operator.
    pub(super) fn grants(&self) -> saya_agent::SessionGrants {
        self.run.borrow().grants.clone().unwrap_or_default()
    }

    /// What the run may do with the session's folder, as
    /// `_meta.saya.workspace` states it.
    pub(super) fn workspace_access(&self) -> Option<Value> {
        self.run.borrow().access.clone()
    }

    /// The run's job, for an operation that needs the run itself; refused
    /// while another operation holds it.
    pub(super) fn run_job(&self) -> Result<Option<Arc<NativeCodingJob>>, &'static str> {
        match self.line.try_borrow() {
            Ok(line) => Ok(line.run_job()),
            Err(_) => Err(RUN_HELD),
        }
    }
}
