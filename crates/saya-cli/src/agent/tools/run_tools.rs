//! The run-tool composite executor: the four fixed harness tool names route
//! to their member executors, everything else falls through to the shared
//! `DatabaseTools` — whose typed `UnsupportedTool` refusal for unknown names
//! makes the fall-through total and predictable. One composite serves both
//! surfaces that carry the run tool members (a run's per-step toolsets and an
//! interactive session), so the dispatch never forks. The loop-assigned
//! `ToolExecutionContext` — the per-call result cap and the turn's
//! cancellation token — rides with the call wherever a member honours it:
//! the fetch member and the database fall-through receive it through
//! `execute_with_context`, so a cancelled turn reaches every lane it
//! touches. `execute` and `execute_with_result_cap` mint fresh,
//! never-cancelled tokens.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{ToolError, ToolExecutionContext, ToolExecutor};

use super::DatabaseTools;
use saya_agent::CancellationToken;
use saya_harness::fetch::FetchTools;

#[cfg(test)]
#[path = "run_tools_cancel_tests.rs"]
mod run_tools_cancel_tests;

/// The composite executor. Each optional member is present only where its
/// surface composed it: a surface without a member refuses that member's
/// names as unknown tools, before any permit is consulted — the
/// hidden-not-advertised discipline applied at dispatch, so an advertised
/// tool and its executor cannot drift apart. The loop-assigned context is
/// forwarded to every member that honours the turn's cancellation — fetch
/// and the database fall-through.
pub(crate) struct RunTools {
    database: Arc<DatabaseTools>,
    /// The fetch member, present only where fetch was composed. Its absence
    /// refuses both fetch names as unknown tools.
    fetch: Option<Arc<FetchTools>>,
    /// The session's live task list, present only where a session composed
    /// it. Its absence refuses `checklist` as an unknown tool — a run has
    /// no session list to write.
    tasks: Option<crate::interactive::session::tasks::SessionTasks>,
    /// The `[tools] allow` list this surface narrowed through. Unstated — the
    /// default — admits every member; stated, a name it removed is refused at
    /// this door exactly as a member the surface never composed is, so the
    /// advertisement and the dispatch cannot drift.
    tools: saya_config::ResolvedTools,
}

include!("run_tools/composition.rs");
include!("run_tools/dispatch.rs");
