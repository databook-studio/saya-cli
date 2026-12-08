//! Session transcript export: one operation behind `saya sessions export`
//! and `/sessions export`. It renders a saved record — turns, one-line tool
//! steps, the direct-command count; never a database row, a connection
//! string or an unredacted string — to a Markdown file written privately,
//! bounded in turns and bytes, and never over an existing file unasked.

mod markdown;
mod scrub;
mod write;

#[cfg(test)]
mod tests_render;
#[cfg(test)]
mod tests_scrub;
#[cfg(test)]
mod tests_steer;
#[cfg(test)]
mod tests_write;

use super::folder::home_dir;
use super::operations::is_path_safe;
use markdown::render_markdown;
use saya_store::{FsSessionStore, RedactedSession, SessionStore};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The most turns one export writes.
pub(crate) const MAX_TURNS: usize = 500;
/// The most bytes one export writes, footer included.
pub(crate) const MAX_BYTES: usize = 2 * 1024 * 1024;

/// How much one export may write before it is cut.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) turns: usize,
    pub(crate) bytes: usize,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            turns: MAX_TURNS,
            bytes: MAX_BYTES,
        }
    }
}

/// What the renderer needs besides the record.
pub(crate) struct ExportContext {
    pub(crate) home: Option<String>,
    pub(crate) updated_unix_ms: Option<u128>,
    pub(crate) bounds: Bounds,
}

/// Where to write and whether an existing file may be replaced.
pub(crate) struct ExportRequest<'a> {
    pub(crate) path: Option<&'a Path>,
    pub(crate) overwrite: bool,
}

/// What one export wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Exported {
    pub(crate) path: PathBuf,
    pub(crate) bytes: usize,
    pub(crate) turns_written: usize,
    pub(crate) turns_total: usize,
    pub(crate) cut: bool,
}

#[derive(Debug)]
pub(crate) enum ExportError {
    NoSuchSession,
    InvalidId,
    Exists(PathBuf),
    NotAFile(PathBuf),
    Write(String),
    Load(String),
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSuchSession => write!(f, "no saved session carries that id"),
            Self::InvalidId => write!(f, "that is not a valid session id"),
            Self::Exists(path) => write!(
                f,
                "{} already exists; pass --overwrite to replace it",
                path.display()
            ),
            Self::NotAFile(path) => {
                write!(f, "{} is not a regular file", path.display())
            }
            Self::Write(why) => write!(f, "could not write the export: {why}"),
            Self::Load(why) => write!(f, "could not read the saved session: {why}"),
        }
    }
}

/// `./saya-session-<id>.md`: the id reduced to filename-safe characters.
pub(crate) fn default_path(id: &str) -> PathBuf {
    let safe: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(24)
        .collect();
    PathBuf::from(format!("saya-session-{safe}.md"))
}

/// Exports a record the caller already holds (the live session's own, for
/// the slash form). The updated time is the saved file's, when it has one.
pub(crate) fn export_record(
    record: &RedactedSession,
    sessions_root: &Path,
    request: &ExportRequest<'_>,
) -> Result<Exported, ExportError> {
    let ctx = ExportContext {
        home: home_dir(),
        updated_unix_ms: saved_modified_ms(sessions_root, &record.id),
        bounds: Bounds::default(),
    };
    export_with(record, &ctx, request)
}

/// Loads the saved session `id` and exports it (`saya sessions export`).
pub(crate) async fn export_saved(
    store: &FsSessionStore,
    sessions_root: &Path,
    id: &str,
    request: &ExportRequest<'_>,
) -> Result<Exported, ExportError> {
    if !is_path_safe(id) {
        return Err(ExportError::InvalidId);
    }
    let record = store
        .load(id)
        .await
        .map_err(|error| ExportError::Load(error.to_string()))?
        .ok_or(ExportError::NoSuchSession)?;
    export_record(&record, sessions_root, request)
}

fn export_with(
    record: &RedactedSession,
    ctx: &ExportContext,
    request: &ExportRequest<'_>,
) -> Result<Exported, ExportError> {
    let path = request
        .path
        .map_or_else(|| default_path(&record.id), Path::to_path_buf);
    let rendered = render_markdown(record, ctx);
    write::write_export(&path, rendered.text.as_bytes(), request.overwrite)?;
    Ok(Exported {
        path,
        bytes: rendered.text.len(),
        turns_written: rendered.turns_written,
        turns_total: record.turns.len(),
        cut: rendered.cut.is_some(),
    })
}

fn saved_modified_ms(sessions_root: &Path, id: &str) -> Option<u128> {
    let modified = std::fs::metadata(sessions_root.join(format!("{id}.json")))
        .ok()?
        .modified()
        .ok()?;
    Some(modified.duration_since(UNIX_EPOCH).ok()?.as_millis())
}

/// The words every surface prints for an export outcome: `(exit code, text)`.
pub(crate) fn render_export(result: &Result<Exported, ExportError>) -> (i32, String) {
    match result {
        Ok(done) => {
            let mut text = format!(
                "Exported {} of {} turns to {} ({} bytes).",
                done.turns_written,
                done.turns_total,
                done.path.display(),
                done.bytes
            );
            if done.cut {
                text.push_str(
                    " The transcript was cut at the export limit; the footer says where.",
                );
            }
            (0, text)
        }
        Err(error) => (super::EXIT_SESSIONS_ERROR, error.to_string()),
    }
}
