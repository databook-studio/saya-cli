//! A run as a surface lists and reads it.

use std::time::UNIX_EPOCH;

use saya_types::redact;

use super::{BackgroundRun, RunStatus};

/// The longest command summary a view carries, in characters.
pub const MAX_COMMAND_CHARS: usize = 200;

/// One run as a surface lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunView {
    pub id: u64,
    /// The command's first line, redacted and cut to [`MAX_COMMAND_CHARS`].
    pub command: String,
    pub status: RunStatus,
    /// When the run started, in milliseconds since the Unix epoch.
    pub started_unix_ms: u64,
}

/// One read of a run's output at an offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutput {
    /// The redacted text of the window.
    pub text: String,
    /// Where the window starts: the offset asked for, or where the kept output
    /// starts when that was already dropped.
    pub offset: u64,
    /// Where the next read starts.
    pub next: u64,
    /// The offset past the last byte the run has written so far.
    pub end: u64,
    /// How many of the bytes before `offset` the request asked for were
    /// already dropped to keep the output bounded.
    pub dropped: u64,
    pub status: RunStatus,
}

impl BackgroundRun {
    /// The run as a list row. Reaps a child that ended first, so a finished
    /// run is never listed as live.
    pub(in super::super) fn view(&self) -> RunView {
        self.poll_exit();
        let first = self.command.lines().next().unwrap_or_default();
        let command: String = redact(first).chars().take(MAX_COMMAND_CHARS).collect();
        RunView {
            id: self.id,
            command,
            status: self.status(),
            started_unix_ms: self
                .started_at
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(0)),
        }
    }

    /// Reads at most `limit` bytes of the run's output from `offset`, without
    /// taking anything from the model's own read.
    pub(in super::super) fn output(&self, offset: u64, limit: usize) -> RunOutput {
        self.poll_exit();
        let window = self.history.read(offset, limit);
        RunOutput {
            text: window.text,
            offset: window.offset,
            next: window.next,
            end: window.end,
            dropped: window.dropped,
            status: self.status(),
        }
    }
}
