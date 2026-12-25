//! The other saved records that belong to one chat: the read-only records of
//! its helpers, and whether another chat names the same job. Read before the
//! chat is deleted; reading only.

use std::collections::BTreeSet;
use std::fs;

use serde::Deserialize;

use crate::private_file::{bounded_read, io_error};
use crate::{FsSessionStore, MAX_SESSION_BYTES, ParentLink, RunLink, StoreError};

/// The prefix of a parent link's `rotation_id` that marks a helper's record:
/// it belongs to its parent, unlike a fork or a successor.
pub const CHILD_ROTATION_MARK: &str = "child-";

/// What else goes, or stays, when a chat is deleted.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Relatives {
    /// Ids of the chat's helper records.
    pub children: Vec<String>,
    /// Jobs other chats' records link: those stay.
    pub linked_elsewhere: BTreeSet<String>,
}

#[derive(Deserialize)]
struct Links {
    #[serde(default)]
    parent: Option<ParentLink>,
    #[serde(default)]
    run: Option<RunLink>,
}

impl FsSessionStore {
    /// The records related to `id`. A record that cannot be read belongs to
    /// nobody.
    pub fn relatives(&self, id: &str) -> Result<Relatives, StoreError> {
        let mut found = Relatives::default();
        let entries = match fs::read_dir(self.sessions_root()) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(found),
            Err(error) => return Err(io_error(error)),
        };
        for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let Some(other) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if other == id {
                continue;
            }
            let Ok(Some(bytes)) = bounded_read(&path, MAX_SESSION_BYTES) else {
                continue;
            };
            let Ok(links) = serde_json::from_slice::<Links>(&bytes) else {
                continue;
            };
            let child = links.parent.is_some_and(|parent| {
                parent.id == id && parent.rotation_id.starts_with(CHILD_ROTATION_MARK)
            });
            if child {
                found.children.push(other.to_owned());
            } else if let Some(run) = links.run {
                found.linked_elsewhere.insert(run.job.as_str().to_owned());
            }
        }
        found.children.sort();
        Ok(found)
    }
}
