//! What one composed run may do with its session's folder, in the words a
//! surface may show somebody.
//!
//! The words name no path and carry no error text: they go to an editor.

use crate::commands::coding::CodingApplication;

/// The access a run has to the folder its session opened in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderAccess {
    /// The run may write the folder.
    Writable,
    /// The run reads the folder's files only, and why.
    ReadOnly(&'static str),
    /// The session has no workspace at all, and why.
    NoWorkspace(&'static str),
}

/// A job of this process holds the folder.
const JOB_HOLDS: &str = "a job is working in this folder";
/// The lock is held, and not by this process.
const PROCESS_HOLDS: &str = "another SAYA process is working in this folder";
/// A run that reads only, with no holder left to name: a resumed run keeps the
/// scope it was first opened with.
pub(crate) const OPENED_IN_USE: &str = "this chat was opened while the folder was in use";
/// The folder cannot root a run.
pub(crate) const NO_WORKSPACE: &str = "this folder cannot be used as a workspace";

/// Why a run just composed over `application` may not write its folder.
pub(super) fn held_reason(application: &CodingApplication) -> &'static str {
    match application.folder_held() {
        Some(true) => JOB_HOLDS,
        Some(false) => PROCESS_HOLDS,
        None => OPENED_IN_USE,
    }
}
