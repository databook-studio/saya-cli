//! The lock: which packages are installed and the commit and digest each is
//! pinned to. It is data, never code — a project may commit one — so reading it
//! is strict and bounded, and nothing in it is trusted until it is checked.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::fetch::is_oid;
use super::fetch::source::{check_ref, check_url};
use super::fsutil::write_atomic;
use super::limits::MAX_LOCK_ENTRIES;
use super::store::is_digest;
use crate::plugins::skills::{is_safe_name, read_capped};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LockError {
    #[error("the lock is refused: {0}")]
    Refused(String),
    #[error("the lock could not be written: {0}")]
    Io(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) url: String,
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub(crate) reference: Option<String>,
    pub(crate) commit: String,
    pub(crate) digest: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    #[serde(default)]
    package: Vec<Entry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Lock {
    pub(crate) entries: Vec<Entry>,
}

fn refused(reason: impl Into<String>) -> LockError {
    LockError::Refused(reason.into())
}

impl Entry {
    fn check(&self) -> Result<(), LockError> {
        if !is_safe_name(&self.name) {
            return Err(refused("a package name is not valid"));
        }
        check_url(&self.url).map_err(|e| refused(e.to_string()))?;
        if let Some(reference) = &self.reference {
            check_ref(reference).map_err(|e| refused(e.to_string()))?;
        }
        if !is_oid(&self.commit) || self.commit.bytes().any(|b| b.is_ascii_uppercase()) {
            return Err(refused("a commit is not a full lowercase commit id"));
        }
        if !is_digest(&self.digest) {
            return Err(refused("a digest is not 64 lowercase hex digits"));
        }
        Ok(())
    }
}

impl Lock {
    /// Reads and checks a lock. A missing file is an empty lock.
    pub(crate) fn read(path: &Path) -> Result<Self, LockError> {
        let Some(text) = read_capped(path).map_err(refused)? else {
            return Ok(Self::default());
        };
        let document: Document = toml::from_str(&text)
            .map_err(|e| refused(e.message().lines().next().unwrap_or("invalid").to_owned()))?;
        if document.package.len() > MAX_LOCK_ENTRIES {
            return Err(refused(format!("more than {MAX_LOCK_ENTRIES} packages")));
        }
        let mut lock = Self::default();
        for entry in document.package {
            entry.check()?;
            if lock.get(&entry.name).is_some() {
                return Err(refused("a package name appears twice"));
            }
            lock.entries.push(entry);
        }
        lock.entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(lock)
    }

    /// Whether one more distinct package would make the lock unreadable.
    pub(crate) fn is_full(&self) -> bool {
        self.entries.len() >= MAX_LOCK_ENTRIES
    }

    pub(crate) fn write(&self, path: &Path) -> Result<(), LockError> {
        if self.entries.len() > MAX_LOCK_ENTRIES {
            return Err(refused(format!("more than {MAX_LOCK_ENTRIES} packages")));
        }
        let document = Document {
            package: self.entries.clone(),
        };
        let text = toml::to_string(&document).map_err(|e| LockError::Io(e.to_string()))?;
        write_atomic(path, text.as_bytes()).map_err(LockError::Io)
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    /// Adds or replaces the entry of that name, keeping the list name-ordered.
    pub(crate) fn put(&mut self, entry: Entry) {
        self.entries.retain(|have| have.name != entry.name);
        self.entries.push(entry);
        self.entries.sort_by(|a, b| a.name.cmp(&b.name));
    }

    pub(crate) fn remove(&mut self, name: &str) -> Option<Entry> {
        let at = self.entries.iter().position(|entry| entry.name == name)?;
        Some(self.entries.remove(at))
    }
}
