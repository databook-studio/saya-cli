//! Which sandbox a command runs in, decided by the mode in force at the call.
//!
//! A shell outlives a mode switch, so the sandbox cannot be fixed when the
//! shell is composed. Each of the two, writable and write-denied, is proven on
//! its first use and kept. Neither ever stands in for the other: a mode that
//! writes nothing with no write-denied proof runs nothing.

use std::path::{Path, PathBuf};

use saya_agent::{ApprovalPolicy, ToolError};
use saya_harness::runner::sandbox::RunnerSpawn;
use tokio::sync::OnceCell;

use super::compose::prove;
use super::tool::ShellTool;

/// How a sandbox is proven for a mode: [`prove`], or a test's stand-in.
pub(super) type Prover = fn(&Path, ApprovalPolicy) -> Option<RunnerSpawn>;

pub(crate) struct Confinements {
    root: PathBuf,
    writable: OnceCell<Option<RunnerSpawn>>,
    write_denied: OnceCell<Option<RunnerSpawn>>,
    prover: Prover,
}

/// Whether a command run under `mode` may change nothing.
fn denies_writes(mode: ApprovalPolicy) -> bool {
    matches!(mode, ApprovalPolicy::ReadOnly | ApprovalPolicy::Never)
}

impl Confinements {
    /// Starts from the one sandbox composition already proved, for the mode it
    /// was composed under.
    pub(super) fn new(root: &Path, composed: ApprovalPolicy, spawn: RunnerSpawn) -> Self {
        let kept = OnceCell::new_with(Some(Some(spawn)));
        let (writable, write_denied) = if denies_writes(composed) {
            (OnceCell::new(), kept)
        } else {
            (kept, OnceCell::new())
        };
        Self {
            root: root.to_path_buf(),
            writable,
            write_denied,
            prover: prove,
        }
    }

    #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
    pub(super) fn with_prover(mut self, prover: Prover) -> Self {
        self.prover = prover;
        self
    }

    /// The sandbox `mode` allows, proven now if this is its first use. `None`
    /// where this host cannot prove it.
    pub(super) async fn for_mode(&self, mode: ApprovalPolicy) -> Option<RunnerSpawn> {
        let (kept, proven_as) = if denies_writes(mode) {
            (&self.write_denied, ApprovalPolicy::ReadOnly)
        } else {
            (&self.writable, ApprovalPolicy::Ask)
        };
        let (root, prover) = (self.root.clone(), self.prover);
        kept.get_or_init(|| async move {
            tokio::task::spawn_blocking(move || prover(&root, proven_as))
                .await
                .ok()
                .flatten()
        })
        .await
        .clone()
    }
}

impl ShellTool {
    /// States the sandboxes this shell chooses between at each call.
    pub(super) fn with_confinements(mut self, confinements: Confinements) -> Self {
        self.confinements = Some(confinements);
        self
    }

    /// The sandbox a sandboxed call runs in now, read from the mode at this
    /// call. Refused where the mode writes nothing and no write-denied sandbox
    /// proves: the writable one never stands in for it.
    pub(super) async fn confinement(&self) -> Result<Option<RunnerSpawn>, ToolError> {
        let Some(confinements) = &self.confinements else {
            return Ok(None);
        };
        let mode = self.policy.mode();
        match confinements.for_mode(mode).await {
            Some(spawn) => Ok(Some(spawn)),
            None => Err(ToolError::Runner(self.policy.unproven(mode).to_owned())),
        }
    }
}
