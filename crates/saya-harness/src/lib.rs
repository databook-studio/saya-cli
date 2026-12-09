//! The saya harness: the workspace, shell runner, coding runtime, fetch
//! policy, and the durable pieces they share.
//!
//! This crate owns the mechanics beneath the interactive session and jobs:
//! where session and run directories live (`paths`), how a single writer
//! claims one (`lock`), and the append-only event journal read back for old
//! runs (`journal`). The fetch module (`fetch`) is the fail-closed decision
//! of where a session may reach: the policy itself performs no network I/O,
//! and the `http_fetch` tool it gates touches the wire only through that
//! policy.

pub mod coding;
pub mod endpoints;
pub mod fetch;
pub mod instructions;
pub mod journal;
pub mod lock;
pub mod paths;
pub mod proc;
pub mod runner;
pub mod runtime;
pub mod session_lifecycle;
pub mod workspace;

use std::path::Path;

use thiserror::Error;

/// Errors from the harness's filesystem and locking surface. Rendered for
/// the user by `saya-cli`; here they stay data.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum HarnessError {
    /// Another live process holds the run; the diagnostic names its pid.
    #[error("run is held by a live process (pid {pid})")]
    LockHeld { pid: u32 },

    /// The lock changed hands while being claimed and no live holder could
    /// be identified; retrying is safe.
    #[error("run lock is contended; no live holder was identified")]
    LockContended,

    /// The path argument is not a usable relative name: NUL bytes, an empty
    /// string, an empty name, or a Windows drive/UNC shape. `.` components
    /// and a trailing slash are skipped — they do not escape the root.
    #[error("workspace path argument is invalid: {path}")]
    InvalidPath { path: String },

    /// The path resolves outside the run workspace: an absolute form outside
    /// the root or a `..` rising above it. The root is named so the model can
    /// spell the path relative to it.
    #[error("workspace path escapes the run workspace rooted at {root}: {path}")]
    PathOutsideRoot { path: String, root: String },

    /// A path component is a symlink. Links are refused, never followed, at
    /// any component.
    #[error("symlink in workspace path is refused: {path}")]
    SymlinkRefused { path: String },

    /// A bound (read cap, entry count, file count) was exceeded.
    #[error("workspace bound exceeded for {path}: found {found}, max {max}")]
    BoundsExceeded { path: String, found: u64, max: u64 },

    /// The file at the path changed identity — a (dev, inode) mismatch
    /// between the pre-open scan and the opened file. The path changed
    /// hands while it was being opened.
    #[error("workspace file changed identity while it was being used: {path}")]
    IdentityChanged { path: String },

    /// The path names something that is not a regular file (a directory, a
    /// fifo, a device).
    #[error("workspace path is not a regular file: {path}")]
    NotRegularFile { path: String },

    /// A range patch names bytes outside the file: the range's end lies past
    /// the file's size, or its start lies past its end. The file is untouched.
    #[error("workspace patch range {start}..{end} lies outside the {size}-byte file: {path}")]
    RangeOutOfBounds {
        path: String,
        start: u64,
        end: u64,
        size: u64,
    },

    /// A range patch's positional precondition failed: the file no longer has
    /// the size the caller measured when choosing the range. The file is
    /// untouched; the caller re-reads and retries.
    #[error(
        "workspace file changed size since it was measured: expected {expected} bytes, found {current}: {path}"
    )]
    LengthMismatch {
        path: String,
        expected: u64,
        current: u64,
    },

    /// A guarded patch's content precondition failed: the file's whole-content
    /// SHA-256 digest at commit time no longer matches the one the caller
    /// observed when choosing the edit — the same-size change a length check
    /// cannot see. The file is untouched; the caller re-reads and retries.
    #[error(
        "workspace file content changed since it was observed: expected digest {expected}, found {current}: {path}"
    )]
    ContentChanged {
        path: String,
        expected: String,
        current: String,
    },

    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
    /// A workspace path expected to exist was absent: the harness's own
    /// scan found no final component. Typed so callers distinguish absence
    /// from refusal (permission, symlink, traversal) without sniffing
    /// rendered error strings. Carries the caller-supplied
    /// workspace-relative name — like every other typed workspace error —
    /// never the absolute host path, which appears only inside `Io`
    /// contexts.
    #[error("workspace path does not exist: {path}")]
    NotFound { path: String },

    /// A create-if-absent refused: the final component already names some
    /// entry — a file or a directory — and creating would clobber it. The
    /// existing entry is left untouched.
    #[error("workspace path already exists: {path}")]
    AlreadyExists { path: String },

    /// A newline-terminated line in the run journal does not parse as a
    /// `RunEvent` — corruption, or an event written by a build that knows
    /// more variants than this one. Fails closed rather than guessed at.
    #[error("run journal is corrupt: line {line} does not parse as a run event")]
    JournalCorrupt { line: usize },

    /// A run event could not be serialized for the journal. Unreachable for
    /// the current event payloads; typed rather than panicked on.
    #[error("run event could not be serialized for the journal: {source}")]
    JournalEncode {
        #[source]
        source: serde_json::Error,
    },

    /// The session was deleted or is being deleted: a tombstone is present,
    /// so its lock can never be acquired and deletion proceeds only under
    /// the session's own lock.
    #[error("session {id} was deleted or is being deleted")]
    SessionDeleted { id: String },

    /// The session store refused a lifecycle operation — an invalid id, a
    /// tombstone that fails closed, or an I/O failure below the store.
    #[error("session store: {source}")]
    Store {
        #[source]
        source: saya_store::StoreError,
    },
}

pub(crate) fn io_error(context: &str, path: &Path, error: std::io::Error) -> HarnessError {
    HarnessError::Io {
        context: format!("{context} {}", path.display()),
        source: error,
    }
}

impl HarnessError {
    /// Whether this error reports an absent path — the harness's own scan
    /// found no final component — as opposed to a refusal (permission,
    /// symlink, traversal, identity). Callers deciding absence must consult
    /// this structure, never rendered error strings: the `Io` contexts wrap
    /// every I/O kind, so substring-matching them cannot tell "no such file"
    /// from "permission denied".
    pub fn is_not_found(&self) -> bool {
        match self {
            HarnessError::NotFound { .. } => true,
            HarnessError::Io { source, .. } => source.kind() == std::io::ErrorKind::NotFound,
            _ => false,
        }
    }
}
