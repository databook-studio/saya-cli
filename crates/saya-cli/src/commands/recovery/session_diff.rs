//! The whole-session diff: every file the session's recorded edits changed, as
//! one net diff per file — the first recorded pre-image against the file now.
//!
//! One operation, every surface: `/diff` runs [`session_diff`] and the TUI pane
//! paints the same typed [`SessionDiff`]; neither reads a file itself. The
//! pre-images are the per-edit store's own (`/recovery`), so a file the session
//! edited twice is one net diff, a file it created and removed is nothing, and
//! a file whose bytes are not text is named with its sizes, never shown.
//!
//! A file whose current bytes are not the last ones Saya wrote was changed on
//! disk by something else since: it is marked, not hidden, and the diff still
//! reads from the first pre-image to what is there now.
//!
//! Bounded, and said so: at most [`MAX_FILES`] files are read (the rest are
//! counted), and the diff rows of all files together stay within
//! [`MAX_ROW_BYTES`] (a file past it keeps its counts and loses its rows).

use super::line_diff::text_side;
use super::sha256_hex;
use crate::change_diff;
use saya_harness::workspace::Workspace;
use saya_store::{CheckpointStoreError, FsSessionStore};
use saya_types::{BeforeImage, CheckpointState, EditCheckpoint, MAX_CHECKPOINT_FILE_BYTES};

/// The most files one session diff reads and shows.
pub(crate) const MAX_FILES: usize = 20;

/// The most diff-row bytes all files together show.
pub(crate) const MAX_ROW_BYTES: usize = 32 * 1024;

/// How the session left one file, against its first pre-image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fate {
    /// The file did not exist before the session's first edit of it.
    Created,
    /// The file existed before and exists now.
    Edited,
    /// The file existed before and is gone now.
    Deleted,
}

/// What is shown of one file's net change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Body {
    /// The diff's rows, and both counts over the whole change.
    Rows {
        rows: Vec<String>,
        added: usize,
        removed: usize,
    },
    /// Not text: named with both sizes, never shown.
    Binary { before_bytes: u64, now_bytes: u64 },
    /// The change is real but the total row budget is spent: counts only.
    Cut { added: usize, removed: usize },
    /// A side could not be read; the sentence says which.
    Unreadable(String),
}

/// One file the session changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileChange {
    pub(crate) path: String,
    pub(crate) fate: Fate,
    /// The file is not what Saya last wrote: changed on disk since.
    pub(crate) on_disk: bool,
    pub(crate) body: Body,
}

/// The session's net change: the files shown, and how many were left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SessionDiff {
    pub(crate) files: Vec<FileChange>,
    /// Edited paths past [`MAX_FILES`], never read.
    pub(crate) more_files: usize,
}

impl SessionDiff {
    /// The files whose rows the byte budget withheld.
    #[cfg(test)]
    pub(crate) fn cut_files(&self) -> usize {
        let cut = |file: &&FileChange| matches!(file.body, Body::Cut { .. });
        self.files.iter().filter(cut).count()
    }
}

/// The net change of every file the session's recorded edits touched.
pub(crate) fn session_diff(
    store: &FsSessionStore,
    session_id: &str,
    workspace: &Workspace,
) -> Result<SessionDiff, String> {
    let records = store
        .list_checkpoints(session_id)
        .map_err(|error| error.to_string())?;
    let mut paths: Vec<(i64, &str)> = Vec::new();
    for record in &records {
        match paths.iter_mut().find(|(_, path)| *path == record.path) {
            Some(seen) => seen.0 = seen.0.min(record.created_unix_ms),
            None => paths.push((record.created_unix_ms, &record.path)),
        }
    }
    // The store stamps whole milliseconds, so files edited in one are ordered by
    // name rather than by an id that carries no order.
    paths.sort_unstable();
    let mut diff = SessionDiff {
        more_files: paths.len().saturating_sub(MAX_FILES),
        ..SessionDiff::default()
    };
    let mut budget = MAX_ROW_BYTES;
    for (_, path) in paths.into_iter().take(MAX_FILES) {
        let edits = in_order(records.iter().filter(|r| r.path == path).collect());
        if let Some(mut file) = net_change(store, session_id, workspace, &edits) {
            fit(&mut file.body, &mut budget);
            diff.files.push(file);
        }
    }
    Ok(diff)
}

/// One path's edits oldest first. Edits stamped in the same millisecond are put
/// in the order their bytes chain: an edit whose before-image is another's
/// result comes after it, so the first pre-image is the file's own.
fn in_order(mut edits: Vec<&EditCheckpoint>) -> Vec<&EditCheckpoint> {
    edits.sort_by_key(|edit| edit.created_unix_ms);
    let mut ordered = Vec::with_capacity(edits.len());
    while !edits.is_empty() {
        let stamp = edits[0].created_unix_ms;
        let tied = edits
            .iter()
            .take_while(|e| e.created_unix_ms == stamp)
            .count();
        let follows =
            |edit: &EditCheckpoint, other: &EditCheckpoint| match (&edit.before, &other.after) {
                (BeforeImage::Present(before), Some(after)) => before.sha256 == after.sha256,
                _ => false,
            };
        let next = (0..tied)
            .find(|&at| !(0..tied).any(|other| other != at && follows(edits[at], edits[other])))
            .unwrap_or(0);
        ordered.push(edits.remove(next));
    }
    ordered
}

/// Spends the row budget on `body`, or turns it into counts when it is spent.
fn fit(body: &mut Body, budget: &mut usize) {
    let Body::Rows {
        rows,
        added,
        removed,
    } = body
    else {
        return;
    };
    let bytes: usize = rows.iter().map(String::len).sum();
    if bytes > *budget {
        *body = Body::Cut {
            added: *added,
            removed: *removed,
        };
    } else {
        *budget -= bytes;
    }
}

/// One path's net change from its edits, oldest first; `None` when the session
/// left nothing to show (created and removed, or put back as it was).
fn net_change(
    store: &FsSessionStore,
    session_id: &str,
    workspace: &Workspace,
    edits: &[&EditCheckpoint],
) -> Option<FileChange> {
    let first = edits.first()?;
    let path = first.path.clone();
    let unreadable = |fate, on_disk, why: String| FileChange {
        path: path.clone(),
        fate,
        on_disk,
        body: Body::Unreadable(why),
    };
    let before = match &first.before {
        BeforeImage::Absent => None,
        _ => match store.read_before_image(session_id, first.id.as_str()) {
            Ok(bytes) => Some(bytes),
            Err(CheckpointStoreError::NotFound) => {
                return Some(unreadable(
                    Fate::Edited,
                    false,
                    "pre-image no longer stored".into(),
                ));
            }
            Err(error) => return Some(unreadable(Fate::Edited, false, error.to_string())),
        },
    };
    let now = match workspace.read(&path, MAX_CHECKPOINT_FILE_BYTES) {
        Ok(read) => Some(read.bytes),
        Err(error) if error.is_not_found() => None,
        Err(error) => return Some(unreadable(Fate::Edited, false, error.to_string())),
    };
    let fate = match (&before, &now) {
        (None, None) => return None,
        (None, Some(_)) => Fate::Created,
        (Some(_), None) => Fate::Deleted,
        (Some(old), Some(new)) if old == new => return None,
        _ => Fate::Edited,
    };
    let last_written = edits
        .iter()
        .rev()
        .find(|edit| edit.state == CheckpointState::Committed)
        .and_then(|edit| edit.after.as_ref());
    let on_disk = last_written.is_some_and(|written| {
        now.as_deref().map(sha256_hex).as_deref() != Some(written.sha256.as_str())
    });
    let body = body_of(
        before.as_deref().unwrap_or(&[]),
        now.as_deref().unwrap_or(&[]),
    );
    Some(FileChange {
        path,
        fate,
        on_disk,
        body,
    })
}

/// The diff, or the sizes of two sides that are not text.
fn body_of(before: &[u8], now: &[u8]) -> Body {
    match (text_side(before), text_side(now)) {
        (Some(old), Some(new)) => {
            let diff = change_diff::between(old, new);
            if diff.rows.is_empty() {
                return Body::Rows {
                    rows: Vec::new(),
                    added: 0,
                    removed: 0,
                };
            }
            Body::Rows {
                rows: diff.rows,
                added: diff.added,
                removed: diff.removed,
            }
        }
        _ => Body::Binary {
            before_bytes: before.len() as u64,
            now_bytes: now.len() as u64,
        },
    }
}
