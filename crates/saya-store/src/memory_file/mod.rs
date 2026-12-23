//! `MEMORY.md`: the choices a person asked Saya to remember, as plain Markdown
//! beside the state database.
//!
//! A section is `## Everywhere` or `## <canonical project root>`, an item is one
//! `- ` line. Everything else in the file is kept byte for byte when Saya writes
//! and ignored when it reads. Ids are derived from section and text, so hand
//! edits need no bookkeeping. A line is screened before it is read, and nothing
//! here carries authority: no permission, sandbox or SQL decision reads it.

mod document;
mod edit;
mod io;
mod migrate;

use std::path::{Path, PathBuf};

use saya_types::{MAX_PREFERENCE_TEXT_BYTES, PreferenceId};
use sha2::{Digest, Sha256};
use thiserror::Error;

use document::Document;
pub use migrate::move_project_preferences;

/// The most bytes of the file that are read, or written.
pub const MAX_MEMORY_FILE_BYTES: u64 = 256 * 1024;
/// The file's name, beside the state database.
pub const MEMORY_FILE_NAME: &str = "MEMORY.md";

/// Where a choice applies.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MemoryScope {
    Everywhere,
    /// A canonical project root.
    Project(String),
}

/// One remembered choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryItem {
    pub id: PreferenceId,
    pub scope: MemoryScope,
    pub text: String,
}

/// What an add did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub item: MemoryItem,
    /// `false` when the choice was already held.
    pub added: bool,
    /// Whether an older line was swapped out.
    pub replaced: bool,
}

/// Why an operation on the file was refused. Messages never echo a choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum MemoryError {
    #[error("MEMORY.md cannot be read: it must be a UTF-8 file of at most 256 KiB, not a link")]
    Unreadable,
    #[error("MEMORY.md cannot be written")]
    Unwritable,
    #[error(
        "a choice is one line of 1 to 1024 bytes of plain text that does not look like a secret"
    )]
    TextNotAccepted,
    #[error("this section already holds 64 choices")]
    TooMany,
    #[error("this section is at its 16 KiB limit")]
    TooMuchText,
    #[error("no choice with that id")]
    NotFound,
    #[error("`replaces` names no line that is held")]
    NotHeld,
}

/// The one file, addressed by path. Cheap to build; every call reads it anew.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryFile {
    path: PathBuf,
}

impl MemoryFile {
    /// The file in the folder that holds `state_db`.
    pub fn beside(state_db: &Path) -> Self {
        let folder = state_db.parent().unwrap_or_else(|| Path::new(""));
        Self {
            path: folder.join(MEMORY_FILE_NAME),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every choice that passes the screen and the section bounds, in file
    /// order. A missing file holds none.
    pub fn items(&self) -> Result<Vec<MemoryItem>, MemoryError> {
        Ok(Document::parse(&io::read(&self.path)?).items())
    }

    /// Remembers `text` under `scope`, in place of the line `replaces`, which
    /// must be held there. Waits for the file's lock on the calling thread.
    pub fn add(
        &self,
        scope: &MemoryScope,
        text: &str,
        replaces: Option<&str>,
    ) -> Result<Added, MemoryError> {
        let text = screen(text).ok_or(MemoryError::TextNotAccepted)?;
        io::change(&self.path, |document| {
            edit::add(document, scope, &text, replaces)
        })
    }

    /// Replaces the text of the choice `id` names, where it stands.
    pub fn edit(&self, id: &PreferenceId, text: &str) -> Result<MemoryItem, MemoryError> {
        let text = screen(text).ok_or(MemoryError::TextNotAccepted)?;
        io::change(&self.path, |document| edit::edit(document, id, &text))
    }

    /// Forgets the choice `id` names; `false` when there is none.
    pub fn forget(&self, id: &PreferenceId) -> Result<bool, MemoryError> {
        io::change(&self.path, |document| Ok(edit::forget(document, id)))
    }

    /// Forgets every choice under `scope`; how many went.
    pub fn forget_all(&self, scope: &MemoryScope) -> Result<usize, MemoryError> {
        io::change(&self.path, |document| Ok(edit::forget_all(document, scope)))
    }
}

/// The id of one choice: a hash over its section and text.
fn id_of(scope: &MemoryScope, text: &str) -> PreferenceId {
    let mut hash = Sha256::new();
    match scope {
        MemoryScope::Everywhere => hash.update(b"everywhere"),
        MemoryScope::Project(root) => hash.update(root.as_bytes()),
    }
    hash.update([0]);
    hash.update(text.as_bytes());
    let hex: String = hash
        .finalize()
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    PreferenceId::parse(&format!("pp-{hex}")).expect("a hashed id matches the pp- shape")
}

/// The line a choice is stored as, or `None` for text that may not be kept or
/// sent: empty, over the bound, carrying control characters, or secret-shaped.
fn screen(text: &str) -> Option<String> {
    let text = text.trim();
    let fine = !text.is_empty()
        && text.len() <= MAX_PREFERENCE_TEXT_BYTES
        && !text.chars().any(|c| c.is_control() && c != '\t')
        && crate::redact(text) == text;
    fine.then(|| text.to_owned())
}
