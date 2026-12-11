use std::sync::Arc;
#[cfg(feature = "databases")]
use std::sync::Mutex;
#[cfg(feature = "databases")]
use std::time::Duration;

use saya_harness::workspace::Workspace;
#[cfg(any(feature = "databases", test))]
use saya_store::SqliteStateStore;

#[cfg(any(feature = "databases", test))]
use crate::connection::ConnectionRegistry;
#[cfg(feature = "databases")]
use crate::contracts::RecallReceipt;
#[cfg(feature = "databases")]
use crate::local_metrics::LocalMetrics;

#[cfg(feature = "databases")]
mod capture;
#[cfg(feature = "databases")]
mod column_health;
mod definitions;
mod dispatch;
#[cfg(feature = "databases")]
mod fan_out;
#[cfg(feature = "databases")]
mod join_check;
#[cfg(feature = "databases")]
mod observations;
#[cfg(feature = "databases")]
// Request-scoped log of override findings. Mirrors `propose/log.rs`; the
// runtime drains it after the loop to emit one `KnowledgeOverridden` event.
mod override_log;
#[cfg(feature = "databases")]
mod recorder;
#[cfg(feature = "databases")]
mod result_shape;

#[cfg(feature = "databases")]
// The capture hook types: the TUI builds the hook from its stream
// channel; the runtime attaches it to the tools; the drain consumes the
// messages it produces.
pub(crate) use capture::{AgentCapture, CaptureEvent, CaptureHook, CaptureRefusalReason};
#[cfg(feature = "databases")]
// `ObservationLog` types the `observations` field; the observation records and
// the drained log are re-exported so the agent runtime's learning wiring
// (`agent::learning`) and the sibling integration test (`observations_tests`)
// can reach them without the private `observations` submodule being public.
pub(crate) use observations::{
    DrainedObservations, ObservationLog, ObservationOutcome, ToolObservation,
};
#[cfg(feature = "databases")]
// `OverrideLog` types the `override_log` field; re-exported so the runtime can
// drain it to emit one `KnowledgeOverridden` event.
pub(crate) use override_log::OverrideLog;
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
    #[cfg(feature = "databases")]
    // `pub(super)` so the sibling `knowledge` module (also a child of
    // `agent::tools`) can resolve a connection and read the privacy/store flags
    // without re-deriving provider policy. Shared (`Arc`) so a run's recall
    // source reads the same connections the tools query: recall selects against
    // the profile identities of the registry the run actually runs on.
    pub(super) registry: Arc<ConnectionRegistry>,
    #[cfg(feature = "databases")]
    pub(super) max_rows: usize,
    #[cfg(feature = "databases")]
    pub(super) allow_query_data: bool,
    #[cfg(feature = "databases")]
    pub(super) state_db: Option<SqliteStateStore>,
    #[cfg(feature = "databases")]
    pub(super) max_concurrent_fan_out_queries: usize,
    #[cfg(feature = "databases")]
    pub(super) fan_out_query_timeout: Duration,
    #[cfg(feature = "databases")]
    /// Request-scoped observation collector. `None` leaves behaviour identical
    // to before Phase 3b-2; recording is a no-op when absent (spec §4). An
    // `Arc` lets the application operation that creates the log keep a handle to
    // drain it after the turn while the tools hold their own reference.
    pub(super) observations: Option<Arc<ObservationLog>>,
    #[cfg(feature = "databases")]
    /// Request-scoped local metrics collector for the turn's question scope.
    /// `None` — every construction that has not called [`Self::with_metrics`]
    /// — leaves behaviour identical: the operation owner records no phase
    /// samples. An `Arc` so the question scope and the tools share one cell.
    pub(super) metrics: Option<Arc<LocalMetrics>>,
    #[cfg(feature = "databases")]
    /// The turn's recall receipt, shared with the override detector. `None` in
    /// tests that drive the executor without a receipt; an absent receipt means
    /// no detection — never a guess. A cell because the plugin holds its chat
    /// toolset behind an `Arc` and installs the turn's receipt on exactly those
    /// tools once recall has run. An `Arc` so the runtime and the tools share
    /// one reference.
    pub(super) recall_receipt: Mutex<Option<Arc<RecallReceipt>>>,
    #[cfg(feature = "databases")]
    /// Request-scoped log of override findings, drained by the runtime to emit
    /// one `KnowledgeOverridden` event. `None` in tests; an absent log
    /// means no event, never a side effect. An `Arc` so the runtime can drain
    /// after the tools consume their clone.
    pub(super) override_log: Option<Arc<OverrideLog>>,
    /// The run's contained workspace, the only file I/O a model-facing tool
    /// reaches. Path resolution is delegated entirely to `Workspace::read` —
    /// nothing here resolves a path itself. `None` (every current path, until
    /// the run engine passes one in) leaves `read` denying with a
    /// typed error: no workspace, no read. An `Arc` so the engine's handle and
    /// the tools share one resolved root.
    pub(super) workspace: Option<Arc<Workspace>>,
    #[cfg(feature = "databases")]
    /// The TUI's capture hook: after one successful single-connection
    /// `bounded_sql_query` it receives the typed result the model saw (or the
    /// over-budget refusal), before the tool's result returns to the loop.
    /// Empty — every headless path — leaves behaviour identical: no hook, no
    /// capture, no message. A cell rather than a plain field because the
    /// plugin holds its chat toolset behind an `Arc` and installs the run's
    /// hook on exactly those tools.
    pub(super) capture_hook: Mutex<Option<CaptureHook>>,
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
