//! `package show`: one installed package as its lock and the verified store
//! state it. Offline and read-only; the store is re-hashed as every load does,
//! and a package that fails that check lists nothing from its files.

use std::path::Path;

use super::lock::{Entry, Lock};
use super::ops::{OpError, lock_path};
use super::registry::{Roots, Scope};
use super::store::Store;
use super::tree::{Item, validate};
use super::trust::Trust;

/// Most installed names an unknown-name error lists.
const MAX_NAMES_LISTED: usize = 20;

/// What the store says about the package's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Content {
    Verified {
        version: String,
        commands: Vec<Item>,
        skills: Vec<Item>,
        readme: bool,
        license: bool,
    },
    /// The store failed its re-hash or the package no longer validates; the
    /// reason is shown and nothing from the files is.
    Failed(String),
    /// A project package the user has not trusted: nothing is read from it.
    Withheld,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Details {
    pub(crate) scope: Scope,
    pub(crate) entry: Entry,
    /// Trust applies to project packages only.
    pub(crate) trusted: Option<bool>,
    pub(crate) content: Content,
}

fn unknown(name: &str, mut names: Vec<String>) -> OpError {
    names.sort();
    names.dedup();
    let shown: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
    let more = names.len().saturating_sub(MAX_NAMES_LISTED);
    names.truncate(MAX_NAMES_LISTED);
    let list = if names.is_empty() {
        "none".to_owned()
    } else if more > 0 {
        format!("{} and {more} more", names.join(", "))
    } else {
        names.join(", ")
    };
    OpError::Unknown {
        name: shown,
        installed: list,
    }
}

fn content_of(store: &Store, entry: &Entry, saya_version: &str) -> Content {
    let files = match store.read(&entry.digest) {
        Ok((_, files)) => files,
        Err(error) => return Content::Failed(error.to_string()),
    };
    let has = |path: &str| files.iter().any(|f| f.path == path);
    let readme = has("README.md") || has("README.txt");
    let license = has("LICENSE") || has("LICENSE.md") || has("LICENSE.txt");
    match validate(files, saya_version) {
        Ok(package) => Content::Verified {
            version: package.manifest.version.clone(),
            commands: package.commands,
            skills: package.skills,
            readme,
            license,
        },
        Err(error) => Content::Failed(error.to_string()),
    }
}

/// The installed package called `name` in each scope that has one.
pub(crate) fn show(
    roots: &Roots,
    workspace: Option<&Path>,
    name: &str,
    saya_version: &str,
) -> Result<Vec<Details>, OpError> {
    let store = Store::new(&roots.state_dir);
    let trust = Trust::new(&roots.state_dir);
    let (mut found, mut names, mut failure) = (Vec::new(), Vec::new(), None);
    for scope in [Scope::User, Scope::Project] {
        let path = match lock_path(roots, scope, workspace) {
            Ok(path) => path,
            Err(OpError::NoWorkspace) => continue,
            Err(error) => {
                failure = Some(error);
                continue;
            }
        };
        let lock = match Lock::read(&path) {
            Ok(lock) => lock,
            Err(error) => {
                failure = Some(error.into());
                continue;
            }
        };
        names.extend(lock.entries.iter().map(|e| e.name.clone()));
        let Some(entry) = lock.get(name).cloned() else {
            continue;
        };
        let trusted = (scope == Scope::Project)
            .then(|| workspace.is_some_and(|project| trust.is_trusted(&entry, project)));
        let content = if trusted == Some(false) {
            Content::Withheld
        } else {
            content_of(&store, &entry, saya_version)
        };
        found.push(Details {
            scope,
            entry,
            trusted,
            content,
        });
    }
    match (found.is_empty(), failure) {
        (false, _) => Ok(found),
        (true, Some(error)) => Err(error),
        (true, None) => Err(unknown(name, names)),
    }
}
