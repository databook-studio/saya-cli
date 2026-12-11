//! The package operations: one implementation behind the CLI, the TUI trust
//! card and any later adapter. Each takes explicit folders and a fetcher, so it
//! runs the same over the real ones and over a temporary home.

use std::path::Path;

use super::fetch::{FetchError, Fetcher, Source};
use super::limits::MAX_LOCK_ENTRIES;
use super::lock::{Entry, Lock, LockError};
use super::registry::{Roots, Scope, project_lock};
use super::store::{Store, StoreError};
use super::tree::{Package, validate};
use super::trust::Trust;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum OpError {
    #[error(transparent)]
    Fetch(#[from] FetchError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Lock(#[from] LockError),
    #[error("{0}")]
    Trust(String),
    #[error("a package named {0} is already installed here; `saya package update` moves it")]
    Exists(String),
    #[error("this lock already holds {0} packages, the most it can; remove one first")]
    LockFull(usize),
    #[error("no package named {0} is installed here")]
    NotInstalled(String),
    #[error("no package named {name} is installed; installed: {installed}")]
    Unknown { name: String, installed: String },
    #[error(
        "the project's .saya folder or its packages.toml is a symbolic link, so it is not used"
    )]
    SymlinkedProjectState,
    #[error("a project package needs a workspace; run this inside a project folder")]
    NoWorkspace,
    #[error("the repository no longer has the pinned commit {0}")]
    PinMoved(String),
    #[error("the package is now named {0}; remove it and add it again to rename it")]
    Renamed(String),
    #[error("the package at the pinned commit differs from what the lock recorded")]
    DigestChanged,
}

/// A fetched, validated package waiting for the user's yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AddPlan {
    pub(crate) source: Source,
    pub(crate) commit: String,
    pub(crate) package: Package,
}

/// The project folder a project-scope operation works in.
pub(super) fn project_of(workspace: Option<&Path>) -> Result<&Path, OpError> {
    workspace.ok_or(OpError::NoWorkspace)
}

/// The lock file of a scope. A project's lock lives where the repository says,
/// so neither `.saya` nor the file may be a symbolic link: one could point the
/// next write anywhere the user can write.
pub(crate) fn lock_path(
    roots: &Roots,
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<std::path::PathBuf, OpError> {
    match scope {
        Scope::User => Ok(roots.user_lock()),
        Scope::Project => {
            let path = workspace.map(project_lock).ok_or(OpError::NoWorkspace)?;
            let linked = |p: &Path| {
                std::fs::symlink_metadata(p).is_ok_and(|meta| meta.file_type().is_symlink())
            };
            let state_folder = path.parent().unwrap_or(&path);
            if linked(state_folder) || linked(&path) {
                return Err(OpError::SymlinkedProjectState);
            }
            Ok(path)
        }
    }
}

/// Refuses an add up front when the scope's lock cannot take another package,
/// so nothing is fetched or written for it. An update replaces an entry and
/// never needs room.
pub(crate) fn ensure_room(
    roots: &Roots,
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<(), OpError> {
    let lock = Lock::read(&lock_path(roots, scope, workspace)?)?;
    if lock.is_full() {
        return Err(OpError::LockFull(MAX_LOCK_ENTRIES));
    }
    Ok(())
}

/// Fetches and validates `source`; nothing is written.
pub(crate) fn plan_add(
    fetcher: &Fetcher,
    source: Source,
    saya_version: &str,
) -> Result<AddPlan, OpError> {
    let fetched = fetcher.fetch(&source)?;
    let package = validate(fetched.files, saya_version).map_err(FetchError::Tree)?;
    Ok(AddPlan {
        source,
        commit: fetched.commit,
        package,
    })
}

pub(super) fn entry_of(plan: &AddPlan) -> Entry {
    Entry {
        name: plan.package.manifest.name.clone(),
        url: plan.source.url.clone(),
        reference: plan.source.reference.clone(),
        commit: plan.commit.clone(),
        digest: plan.package.digest.clone(),
    }
}

/// Installs a planned package and pins it in the scope's lock. A project add is
/// the user's own decision, so it is also recorded as trusted.
pub(crate) fn install(
    roots: &Roots,
    scope: Scope,
    workspace: Option<&Path>,
    plan: &AddPlan,
) -> Result<Entry, OpError> {
    let path = lock_path(roots, scope, workspace)?;
    let mut lock = Lock::read(&path)?;
    let entry = entry_of(plan);
    if lock.get(&entry.name).is_some() {
        return Err(OpError::Exists(entry.name));
    }
    if lock.is_full() {
        return Err(OpError::LockFull(MAX_LOCK_ENTRIES));
    }
    Store::new(&roots.state_dir).install(&plan.package)?;
    lock.put(entry.clone());
    lock.write(&path)?;
    if scope == Scope::Project {
        Trust::new(&roots.state_dir)
            .trust(&entry, project_of(workspace)?)
            .map_err(OpError::Trust)?;
    }
    Ok(entry)
}

/// Trusts a project lock entry and makes sure its files are in the store: the
/// pinned commit is fetched when they are not, and must hash to the digest the
/// lock recorded. Nothing is trusted unless the files are.
pub(crate) fn trust_and_install(
    roots: &Roots,
    fetcher: &Fetcher,
    entry: &Entry,
    project: &Path,
    saya_version: &str,
) -> Result<(), OpError> {
    let store = Store::new(&roots.state_dir);
    // Files already in the store prove nothing about the url and commit a
    // repository's lock puts beside their digest; only a pin the user
    // installed themselves is known to belong together. Anything else is
    // fetched and compared.
    let known = store.verify(&entry.digest).is_ok() && user_installed(roots, entry);
    if !known {
        let source = Source {
            url: entry.url.clone(),
            reference: Some(entry.commit.clone()),
        };
        let plan = plan_add(fetcher, source, saya_version)?;
        if plan.commit != entry.commit {
            return Err(OpError::PinMoved(entry.commit.clone()));
        }
        if plan.package.digest != entry.digest {
            return Err(OpError::DigestChanged);
        }
        store.install(&plan.package)?;
    }
    Trust::new(&roots.state_dir)
        .trust(entry, project)
        .map_err(OpError::Trust)
}

/// Whether the user's own lock holds exactly this url, commit and digest.
fn user_installed(roots: &Roots, entry: &Entry) -> bool {
    Lock::read(&roots.user_lock()).is_ok_and(|lock| {
        lock.entries
            .iter()
            .any(|e| e.url == entry.url && e.commit == entry.commit && e.digest == entry.digest)
    })
}

/// Removes a package from one scope's lock, and its trust line. The files stay
/// in the store: it is shared by every workspace, and another project may pin
/// the same digest in a lock this one cannot see.
pub(crate) fn remove(
    roots: &Roots,
    scope: Scope,
    workspace: Option<&Path>,
    name: &str,
) -> Result<Entry, OpError> {
    let path = lock_path(roots, scope, workspace)?;
    let mut lock = Lock::read(&path)?;
    let entry = lock
        .remove(name)
        .ok_or_else(|| OpError::NotInstalled(name.to_owned()))?;
    lock.write(&path)?;
    if scope == Scope::Project {
        Trust::new(&roots.state_dir)
            .forget(&entry, project_of(workspace)?)
            .map_err(OpError::Trust)?;
    }
    Ok(entry)
}

/// How one locked package stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Status {
    Ok,
    Missing,
    Changed(String),
    Untrusted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) scope: Scope,
    pub(crate) entry: Entry,
    pub(crate) status: Status,
}

/// Every locked package with its status, offline: nothing is fetched. A lock
/// that cannot be read is a problem line, never a panic.
pub(crate) fn rows(roots: &Roots, workspace: Option<&Path>) -> (Vec<Row>, Vec<String>) {
    let store = Store::new(&roots.state_dir);
    let trust = Trust::new(&roots.state_dir);
    let (mut rows, mut problems) = (Vec::new(), Vec::new());
    for scope in [Scope::User, Scope::Project] {
        let path = match lock_path(roots, scope, workspace) {
            Ok(path) => path,
            Err(OpError::NoWorkspace) => continue,
            Err(error) => {
                problems.push(format!("the project's packages: {error}"));
                continue;
            }
        };
        match Lock::read(&path) {
            Ok(lock) => {
                for entry in lock.entries {
                    let status = if scope == Scope::Project
                        && !workspace.is_some_and(|project| trust.is_trusted(&entry, project))
                    {
                        Status::Untrusted
                    } else {
                        match store.verify(&entry.digest) {
                            Ok(_) => Status::Ok,
                            Err(StoreError::Missing) => Status::Missing,
                            Err(error) => Status::Changed(error.to_string()),
                        }
                    };
                    rows.push(Row {
                        scope,
                        entry,
                        status,
                    });
                }
            }
            Err(error) => problems.push(format!("{}: {error}", path.display())),
        }
    }
    (rows, problems)
}

pub(crate) use super::ops_show::{Content, Details, show};
pub(crate) use super::ops_update::{Change, Outcome, UpdatePlan, apply_update, plan_update};
