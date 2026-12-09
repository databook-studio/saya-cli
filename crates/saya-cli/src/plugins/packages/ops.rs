//! The package operations: one implementation behind the CLI, the TUI trust
//! card and any later adapter. Each takes explicit folders and a fetcher, so it
//! runs the same over the real ones and over a temporary home.

use std::path::Path;

use super::fetch::{FetchError, Fetcher, Source};
use super::lock::{Entry, Lock, LockError};
use super::registry::{Roots, Scope, project_lock};
use super::store::{Store, StoreError};
use super::tree::{File, Package, validate};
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
    #[error("no package named {0} is installed here")]
    NotInstalled(String),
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

pub(crate) fn lock_path(
    roots: &Roots,
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<std::path::PathBuf, OpError> {
    match scope {
        Scope::User => Ok(roots.user_lock()),
        Scope::Project => workspace.map(project_lock).ok_or(OpError::NoWorkspace),
    }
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

fn entry_of(plan: &AddPlan) -> Entry {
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
    Store::new(&roots.state_dir).install(&plan.package)?;
    lock.put(entry.clone());
    lock.write(&path)?;
    if scope == Scope::Project {
        Trust::new(&roots.state_dir)
            .trust(&entry)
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
    saya_version: &str,
) -> Result<(), OpError> {
    let store = Store::new(&roots.state_dir);
    if store.verify(&entry.digest).is_err() {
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
        .trust(entry)
        .map_err(OpError::Trust)
}

/// Removes a package from one scope's lock, and its files when nothing else
/// the user or this project locks still needs them.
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
            .forget(&entry)
            .map_err(OpError::Trust)?;
    }
    free_if_unused(roots, workspace, &entry.digest)?;
    Ok(entry)
}

/// Deletes a stored package unless a lock the user or this project holds still
/// pins it.
fn free_if_unused(roots: &Roots, workspace: Option<&Path>, digest: &str) -> Result<(), OpError> {
    let still_used = [Scope::User, Scope::Project].into_iter().any(|other| {
        lock_path(roots, other, workspace)
            .ok()
            .and_then(|p| Lock::read(&p).ok())
            .is_some_and(|l| l.entries.iter().any(|e| e.digest == digest))
    });
    if !still_used {
        Store::new(&roots.state_dir).remove(digest)?;
    }
    Ok(())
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
        let Ok(path) = lock_path(roots, scope, workspace) else {
            continue;
        };
        match Lock::read(&path) {
            Ok(lock) => {
                for entry in lock.entries {
                    let status = if scope == Scope::Project && !trust.is_trusted(&entry) {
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

/// How one file differs between two versions of a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    Added(String),
    Removed(String),
    Changed(String),
}

/// The files that differ, path-ordered.
pub(crate) fn diff(old: &[File], new: &[File]) -> Vec<Change> {
    use std::collections::BTreeMap;
    let old: BTreeMap<&str, &[u8]> = old
        .iter()
        .map(|f| (f.path.as_str(), f.bytes.as_slice()))
        .collect();
    let new: BTreeMap<&str, &[u8]> = new
        .iter()
        .map(|f| (f.path.as_str(), f.bytes.as_slice()))
        .collect();
    let mut paths: Vec<&str> = old.keys().chain(new.keys()).copied().collect();
    paths.sort_unstable();
    paths.dedup();
    paths
        .into_iter()
        .filter_map(|path| match (old.get(path), new.get(path)) {
            (Some(_), None) => Some(Change::Removed(path.to_owned())),
            (None, Some(_)) => Some(Change::Added(path.to_owned())),
            (Some(a), Some(b)) if a != b => Some(Change::Changed(path.to_owned())),
            _ => None,
        })
        .collect()
}

/// A package moving to a newer (or other) commit, waiting for the user's yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UpdatePlan {
    pub(crate) scope: Scope,
    pub(crate) old: Entry,
    pub(crate) new: AddPlan,
    pub(crate) changes: Vec<Change>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    UpToDate(Entry),
    Plan(Box<UpdatePlan>),
}

/// Re-fetches the ref a package was added from. Nothing is written.
pub(crate) fn plan_update(
    roots: &Roots,
    scope: Scope,
    workspace: Option<&Path>,
    fetcher: &Fetcher,
    name: &str,
    saya_version: &str,
) -> Result<Outcome, OpError> {
    let lock = Lock::read(&lock_path(roots, scope, workspace)?)?;
    let old = lock
        .get(name)
        .cloned()
        .ok_or_else(|| OpError::NotInstalled(name.to_owned()))?;
    let source = Source {
        url: old.url.clone(),
        reference: old.reference.clone(),
    };
    let new = plan_add(fetcher, source, saya_version)?;
    if new.package.manifest.name != old.name {
        return Err(OpError::Renamed(new.package.manifest.name));
    }
    if new.commit == old.commit && new.package.digest == old.digest {
        return Ok(Outcome::UpToDate(old));
    }
    // A copy that no longer verifies is not a baseline: everything is new.
    let changes = match Store::new(&roots.state_dir).read(&old.digest) {
        Ok((_, files)) => diff(&files, &new.package.files),
        Err(_) => new
            .package
            .files
            .iter()
            .map(|f| Change::Added(f.path.clone()))
            .collect(),
    };
    Ok(Outcome::Plan(Box::new(UpdatePlan {
        scope,
        old,
        new,
        changes,
    })))
}

/// Re-pins the package at the planned commit. A project package's trust moves
/// with the pin: the user's yes to this update is the trust decision.
pub(crate) fn apply_update(
    roots: &Roots,
    workspace: Option<&Path>,
    plan: &UpdatePlan,
) -> Result<Entry, OpError> {
    let path = lock_path(roots, plan.scope, workspace)?;
    let mut lock = Lock::read(&path)?;
    let entry = Entry {
        name: plan.old.name.clone(),
        ..entry_of(&plan.new)
    };
    Store::new(&roots.state_dir).install(&plan.new.package)?;
    lock.put(entry.clone());
    lock.write(&path)?;
    if plan.scope == Scope::Project {
        let trust = Trust::new(&roots.state_dir);
        trust.forget(&plan.old).map_err(OpError::Trust)?;
        trust.trust(&entry).map_err(OpError::Trust)?;
    }
    free_if_unused(roots, workspace, &plan.old.digest)?;
    Ok(entry)
}
