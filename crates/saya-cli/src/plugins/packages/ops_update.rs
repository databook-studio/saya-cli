//! Updating an installed package: re-fetch the ref it was added from, say what
//! changed, and re-pin only on the caller's say-so.

use std::path::Path;

use super::fetch::{Fetcher, Source};
use super::lock::{Entry, Lock};
use super::ops::{AddPlan, OpError, entry_of, free_if_unused, lock_path, plan_add, project_of};
use super::registry::{Roots, Scope};
use super::store::Store;
use super::tree::File;
use super::trust::Trust;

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
        let project = project_of(workspace)?;
        trust.forget(&plan.old, project).map_err(OpError::Trust)?;
        trust.trust(&entry, project).map_err(OpError::Trust)?;
    }
    free_if_unused(roots, workspace, &plan.old.digest)?;
    Ok(entry)
}
