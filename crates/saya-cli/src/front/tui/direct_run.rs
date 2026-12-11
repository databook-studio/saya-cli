//! What a direct command needs from the launch.
//!
//! The commands themselves — `/sql`, `/export`, `/chart`, `/investigation` —
//! are [`super::direct_sql`]'s, and exist only with the `databases` feature.

use std::sync::Arc;

use saya_store::SqliteStateStore;

use super::direct_trust::TrustStore;
use super::live::LiveRuntime;
use crate::render::RenderFormat;

/// What a direct command needs from the launch: the composed runtime its query
/// runs against, the state store `/investigation` writes through, the render
/// format, and the store a workspace answer binds through.
pub(crate) struct DirectDeps {
    /// The configuration in force, read fresh per command: a reload swaps it,
    /// and the command that starts afterwards runs on the new one.
    pub(crate) runtime: Arc<LiveRuntime>,
    pub(crate) state_db: SqliteStateStore,
    pub(crate) format: RenderFormat,
    pub(crate) trust: Arc<dyn TrustStore>,
}

#[cfg(feature = "databases")]
pub(crate) use super::direct_sql::perform;
