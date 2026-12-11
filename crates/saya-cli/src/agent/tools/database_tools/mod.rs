use std::sync::Arc;

use saya_harness::workspace::Workspace;

mod definitions;
mod dispatch;
#[cfg_attr(feature = "databases", path = "sql.rs")]
#[cfg_attr(not(feature = "databases"), path = "sql_none.rs")]
pub(crate) mod sql;

use sql::SqlParts;

// The workspace tool bounds type the workspace tools' harness arguments.
// Re-exported for tests only, so the sibling tests build oversized files and
// over-bound directories against the exact bounds rather than copies of them
// that can go stale. Gated rather than `allow(unused_imports)`: the imports
// genuinely are test-only, and saying so is better than silencing the lint
// that noticed.
pub(in crate::agent::tools) use super::workspace::MISSING_FILE_NOT_A_REPLACE;
#[cfg(test)]
pub(crate) use super::workspace::WORKSPACE_EDIT_MAX_BYTES;
#[cfg(test)]
pub(crate) use super::workspace::WORKSPACE_GLOB_MAX_MATCHES;
#[cfg(test)]
pub(crate) use super::workspace::WORKSPACE_LIST_MAX_ENTRIES;
#[cfg(test)]
pub(crate) use super::workspace::{MAX_IMAGE_BYTES, WORKSPACE_READ_MAX_BYTES};
#[cfg(test)]
pub(crate) use super::workspace::{
    WORKSPACE_GREP_MAX_FILE_BYTES, WORKSPACE_GREP_MAX_LINE_BYTES, WORKSPACE_GREP_MAX_MATCHES,
};

#[cfg(test)]
pub(crate) use super::workspace::WORKSPACE_WRITE_MAX_BYTES;

/// Agent tools for inspecting and querying configured database connections.
pub(crate) struct DatabaseTools {
    pub(super) workspace_tasks: Arc<super::workspace::WorkspaceTasks>,
    pub(super) read_witnesses: Arc<super::workspace::ReadWitnesses>,
    /// What the SQL tools hold (`sql`); empty without the `databases` feature.
    #[allow(dead_code)] // read only by the SQL tools
    pub(super) sql: SqlParts,
    /// The run's contained workspace, the only file I/O a model-facing tool
    /// reaches. Path resolution is delegated entirely to `Workspace::read` —
    /// nothing here resolves a path itself. `None` (every current path, until
    /// the run engine passes one in) leaves `read` denying with a
    /// typed error: no workspace, no read. An `Arc` so the engine's handle and
    /// the tools share one resolved root.
    pub(super) workspace: Option<Arc<Workspace>>,
    /// Default result cap for direct executor calls. Agent-loop calls receive
    /// their exact per-call share through `ToolExecutor::execute_with_result_cap`.
    pub(super) context_byte_budget: usize,
    /// The session's checkpoint recorder for direct file-tool edits. The
    /// session wiring attaches one per turn wherever the session has a
    /// bound workspace and a recovery handle; `None` — the one-shot `ask`
    /// path and every non-session construction — leaves
    /// behaviour identical: no capture, no cleanup, no `recovery` field
    /// in any result. With a recorder attached but the flag off (the
    /// default) behaviour is identical too.
    pub(super) checkpoints: Option<super::workspace::checkpoint::CheckpointRecorder>,
    /// This job's own shell-output spool directory. `read` and `grep` reach
    /// exactly this directory and nothing else outside the workspace; another
    /// session's spool is a different directory and stays unreachable.
    pub(super) spool_dir: Option<std::path::PathBuf>,
    /// Test-only seam: runs after the anchor resolves and before the guarded
    /// commit, so a test can simulate a concurrent writer and prove the commit
    /// re-verifies the digest it resolved against.
    #[cfg(test)]
    pub(super) before_commit: Option<Arc<dyn Fn() + Send + Sync>>,
}

include!("constructors.rs");
include!("attachments.rs");

#[cfg(test)]
mod tests {
    use super::*;

    include!("tests/definitions.rs");
}
