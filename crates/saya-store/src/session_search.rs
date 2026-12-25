//! A text search over saved chats: titles and what was said, newest first,
//! within a bound on files, bytes and time. Reading only: a record that cannot
//! be read is skipped, never moved.

use std::fs;
use std::time::{Instant, UNIX_EPOCH};

use crate::private_file::bounded_read;
use crate::redaction::redact;
use crate::session_lifecycle::tombstone;
use crate::{FsSessionStore, MAX_SESSION_BYTES, RedactedSession, StoreError};

/// The longest snippet, in characters.
pub const SNIPPET_CHARS: usize = 160;
/// How much of the snippet leads the match.
const LEAD_CHARS: usize = 40;

/// How far one search may go.
#[derive(Debug, Clone, Copy)]
pub struct SearchBounds {
    pub max_files: usize,
    pub max_bytes: u64,
    pub deadline: Instant,
}

/// One chat the words were found in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub id: String,
    pub workspace_root: Option<String>,
    /// The saved title, when there is one.
    pub title: Option<String>,
    /// The first question, which names a chat without a saved title.
    pub first_user: Option<String>,
    pub modified_unix_ms: u128,
    pub snippet: String,
}

#[derive(Debug, Default)]
pub struct SearchOutcome {
    pub hits: Vec<SearchHit>,
    /// A bound, the limit or a cancel left chats unread.
    pub truncated: bool,
}

impl FsSessionStore {
    /// The newest chats holding `query`, case ignored, at most `limit`. `keep`
    /// judges a chat by its folder; `stop` is asked before each saved file is
    /// listed and before each record is read.
    pub fn search(
        &self,
        query: &str,
        limit: usize,
        bounds: SearchBounds,
        keep: &dyn Fn(Option<&str>) -> bool,
        stop: &dyn Fn() -> bool,
    ) -> Result<SearchOutcome, StoreError> {
        let needle = lowered(query);
        let mut outcome = SearchOutcome::default();
        let mut read = 0_u64;
        let halted = || Instant::now() >= bounds.deadline || stop();
        let Some(records) = self.newest_records(&halted)? else {
            // A part of a listing is in no order, so none of it is read.
            outcome.truncated = true;
            return Ok(outcome);
        };
        let mut records = records.into_iter().enumerate();
        for (index, (modified_unix_ns, id)) in &mut records {
            if outcome.hits.len() == limit
                || index == bounds.max_files
                || read >= bounds.max_bytes
                || halted()
            {
                outcome.truncated = true;
                break;
            }
            let Some(bytes) = bounded_read(&self.path(&id)?, MAX_SESSION_BYTES)
                .ok()
                .flatten()
            else {
                continue;
            };
            read = read.saturating_add(bytes.len() as u64);
            let Ok(record) = serde_json::from_slice::<RedactedSession>(&bytes) else {
                continue;
            };
            if !keep(record.workspace_root.as_deref()) {
                continue;
            }
            let Some(snippet) = found(&record, &needle) else {
                continue;
            };
            outcome.hits.push(SearchHit {
                first_user: record.turns.first().map(|turn| turn.user.clone()),
                id: record.id,
                workspace_root: record.workspace_root,
                title: record.title,
                modified_unix_ms: modified_unix_ns / 1_000_000,
                snippet,
            });
        }
        Ok(outcome)
    }

    /// Every saved record's time and id, newest first; `None` once `halted`
    /// says to stop.
    fn newest_records(
        &self,
        halted: &dyn Fn() -> bool,
    ) -> Result<Option<Vec<(u128, String)>>, StoreError> {
        let entries = match fs::read_dir(self.sessions_root()) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Some(Vec::new()));
            }
            Err(_) => return Err(StoreError::unavailable()),
        };
        let deleted = tombstone::deleted_ids(self.sessions_root())?;
        let mut records = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            if halted() {
                return Ok(None);
            }
            let record = || {
                let path = entry.path();
                if path.extension()? != "json" {
                    return None;
                }
                let id = path.file_stem()?.to_str()?.to_owned();
                if deleted.binary_search(&id).is_ok() {
                    return None;
                }
                let modified = entry.metadata().and_then(|meta| meta.modified()).ok()?;
                Some((modified.duration_since(UNIX_EPOCH).ok()?.as_nanos(), id))
            };
            records.extend(record());
        }
        records.sort_unstable_by(|left, right| right.cmp(left));
        Ok(Some(records))
    }
}

/// One character in lower case, so positions in the lowered text are positions
/// in the text.
fn lowered(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

/// A snippet around the first place `needle` is said: the newest words first,
/// then the title. Words that redaction hides are not found.
fn found(record: &RedactedSession, needle: &str) -> Option<String> {
    let said = record
        .turns
        .iter()
        .rev()
        .flat_map(|turn| [&turn.user, &turn.assistant]);
    said.chain(&record.title).find_map(|text| {
        if !lowered(text).contains(needle) {
            return None;
        }
        snippet(&redact(text), needle)
    })
}

fn snippet(text: &str, needle: &str) -> Option<String> {
    let line: Vec<char> = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .collect();
    let lower = lowered(&line.iter().collect::<String>());
    let at = lower[..lower.find(needle)?].chars().count();
    let room = SNIPPET_CHARS - 2;
    let start = at
        .saturating_sub(LEAD_CHARS)
        .min(line.len().saturating_sub(room));
    let end = line.len().min(start + room);
    let mut out: String = line[start..end].iter().collect();
    if start > 0 {
        out.insert(0, '…');
    }
    if end < line.len() {
        out.push('…');
    }
    Some(out)
}
