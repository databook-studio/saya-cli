//! The session constructors: a host opened over the configured state root, or over
//! one the surface stated.

use super::CodingApplication;
use super::CodingError;
use crate::cli::RootMode;
use crate::config::runtime::RuntimeConfig;
use saya_agent::CancellationToken;
use saya_store::SqliteStateStore;
use std::{path::Path, sync::Arc};

impl CodingApplication {
    pub(crate) async fn session(
        runtime: RuntimeConfig,
        store: SqliteStateStore,
        repository: &Path,
        mode: RootMode,
        token: &CancellationToken,
    ) -> Result<Arc<Self>, CodingError> {
        let (root, program_dir) = super::super::root_mode::session_inputs(&runtime)?;
        Self::open_default_with_mode(
            runtime,
            store,
            repository,
            &root,
            &super::super::cli::find_git()?,
            &program_dir,
            mode,
            token,
        )
        .await
    }

    /// The same session over a state root the surface stated: a one-shot ask
    /// keeps its job's records outside the folder it asks about, so it names the
    /// root they go under instead of taking the configured one.
    pub(crate) async fn session_over(
        runtime: RuntimeConfig,
        store: SqliteStateStore,
        repository: &Path,
        mode: RootMode,
        state_root: &Path,
        token: &CancellationToken,
    ) -> Result<Arc<Self>, CodingError> {
        let (root, program_dir) =
            super::super::root_mode::session_inputs_over(&runtime, state_root)?;
        Self::open_default_with_mode(
            runtime,
            store,
            repository,
            &root,
            &super::super::cli::find_git()?,
            &program_dir,
            mode,
            token,
        )
        .await
    }
}
