//! How a background run stands and what one read reported, split from the run
//! itself ([`super`]).

use crate::runner::output::StreamCapture;

/// How a background run stands: still going, or the honest account of how it
/// ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    Running,
    /// The command ended on its own. `None` when a signal ended it.
    Exited {
        exit_code: Option<i32>,
    },
    /// `shell_kill` ended it.
    Killed,
    /// The job's cancellation ended it.
    Cancelled,
}

impl RunStatus {
    /// Whether the run is still going.
    pub fn is_running(self) -> bool {
        matches!(self, Self::Running)
    }

    /// Whether the run has ended. A read that sees this releases the run's
    /// record: the caller has the status and the last output, and the slot is
    /// free for the next start.
    pub fn is_terminal(self) -> bool {
        !self.is_running()
    }

    /// The word the tool reports, so the model reads the same status the shell
    /// recorded.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Exited { .. } => "exited",
            Self::Killed => "killed",
            Self::Cancelled => "cancelled",
        }
    }

    /// The exit code, where the run ended on its own with one.
    pub fn exit_code(self) -> Option<i32> {
        match self {
            Self::Exited { exit_code } => exit_code,
            Self::Running | Self::Killed | Self::Cancelled => None,
        }
    }
}

/// What one read reported: the run's status, and the output it wrote since the
/// last read — redacted, ring-bounded, and reported truncated exactly as a
/// joined capture is.
#[derive(Debug, Clone)]
pub struct ReadReport {
    pub id: u64,
    pub status: RunStatus,
    pub stdout: StreamCapture,
    pub stderr: StreamCapture,
}

impl ReadReport {
    /// Whether either stream's unread bytes outgrew the ring.
    pub fn truncated(&self) -> bool {
        self.stdout.truncated || self.stderr.truncated
    }
}
