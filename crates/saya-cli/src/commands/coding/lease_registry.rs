//! Who in this process holds each in-place root, and who runs beside the
//! holder.
//!
//! The lock file says only that somebody holds a root. This record says who of
//! ours does — a session's run or a job — and which runs were admitted beside
//! it, so the lock is handed on rather than released when the holder ends. One
//! mutex covers the whole record: admitting a run and handing the folder on
//! cannot interleave.
//!
//! Lock order: this record first, then a run's lease slot. A slot upgraded here
//! is kept until the record's guard is dropped, because dropping the last
//! handle of a held lease comes back to this record.

use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak},
};

use super::CodingError;
use super::in_place_lease::{InPlaceLease, LeaseCell, LockHandle};

/// What holds a root, or asks to run beside its holder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LeaseKind {
    /// A chat session's run (and every `saya ask`): sessions of one process
    /// share a folder.
    Session,
    /// A job: one per folder, beside the session that started it.
    Job,
}

/// A run asking for a root: the name its lease states (the session it belongs
/// to, or its own job id), the session it states as parent, and its job id.
pub(super) struct Claim<'a> {
    pub(super) name: &'a str,
    pub(super) parent: Option<&'a str>,
    pub(super) kind: LeaseKind,
    pub(super) job: &'a str,
}

struct Owner {
    name: String,
    kind: LeaseKind,
}

/// One run admitted beside a lease, and the slot that would receive the lock if
/// the holder ends first. The slot is weak: a run that is gone is not a place
/// to hand a folder to.
struct Dependent {
    name: String,
    job: String,
    kind: LeaseKind,
    slot: Weak<Mutex<Option<InPlaceLease>>>,
}

#[derive(Default)]
struct Registry {
    owners: BTreeMap<String, Owner>,
    dependents: BTreeMap<String, Vec<Dependent>>,
    /// The roots this process gave up and has not leased again. A read that
    /// follows such a release rides out the descriptor a child forked while the
    /// lock was held still keeps.
    #[cfg(unix)]
    released: std::collections::BTreeSet<String>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Registry {
    fn lease(&mut self, root_id: &str, name: &str, kind: LeaseKind) {
        let name = name.to_owned();
        self.owners.insert(root_id.to_owned(), Owner { name, kind });
        #[cfg(unix)]
        self.released.remove(root_id);
    }

    /// Whether a job that belongs to somebody other than `name` is running
    /// beside the lease on `root_id`.
    fn foreign_job(&self, root_id: &str, name: &str, keep: &mut Vec<LeaseCell>) -> bool {
        self.dependents
            .get(root_id)
            .into_iter()
            .flatten()
            .filter(|dependent| dependent.kind == LeaseKind::Job && dependent.name != name)
            .filter_map(|dependent| dependent.slot.upgrade())
            .any(|slot| {
                let running = slot
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .is_some();
                keep.push(slot);
                running
            })
    }

    /// The next run to hand `root_id` to: a session's run before any job, then
    /// the newest job.
    fn next_dependent(&mut self, root_id: &str) -> Option<Dependent> {
        let waiting = self.dependents.get_mut(root_id)?;
        let session = waiting
            .iter()
            .position(|dependent| dependent.kind == LeaseKind::Session);
        let next = match session {
            Some(at) => Some(waiting.remove(at)),
            None => waiting.pop(),
        };
        if waiting.is_empty() {
            self.dependents.remove(root_id);
        }
        next
    }
}

/// Admits `claim` to `root_id`. With nobody of ours holding it, `lock` takes
/// the lock file and the claim owns the root. Otherwise the claim is admitted as
/// a dependent — holding no lock — when it states the holder as its parent, or
/// when both are sessions; and never while somebody else's job runs there.
pub(super) fn claim(
    root_id: &str,
    claim: &Claim<'_>,
    lock: impl FnOnce() -> Result<InPlaceLease, CodingError>,
) -> Result<LeaseCell, CodingError> {
    // Declared before the guard, so it drops after it.
    let mut keep = Vec::new();
    let mut registry = registry();
    let Some(owner) = registry.owners.get(root_id) else {
        let lease = lock()?;
        registry.lease(root_id, claim.name, claim.kind);
        return Ok(Arc::new(Mutex::new(Some(lease))));
    };
    let started_by_holder = claim.parent == Some(owner.name.as_str());
    let both_sessions = claim.kind == LeaseKind::Session && owner.kind == LeaseKind::Session;
    if !(started_by_holder || both_sessions) || registry.foreign_job(root_id, claim.name, &mut keep)
    {
        return Err(CodingError::InPlaceRootBusy);
    }
    let cell: LeaseCell = Arc::new(Mutex::new(Some(InPlaceLease::dependent(root_id))));
    let waiting = registry.dependents.entry(root_id.to_owned()).or_default();
    waiting.retain(|dependent| dependent.slot.strong_count() > 0);
    waiting.push(Dependent {
        name: claim.name.to_owned(),
        job: claim.job.to_owned(),
        kind: claim.kind,
        slot: Arc::downgrade(&cell),
    });
    Ok(cell)
}

/// Whether the session named `session` may write `root_id`, which this process
/// holds: the lease names it, or a session holds it — and no job of somebody
/// else runs there. The same rule [`claim`] applies.
pub(crate) fn admits_session(root_id: &str, session: &str) -> bool {
    let mut keep = Vec::new();
    let registry = registry();
    registry.owners.get(root_id).is_some_and(|owner| {
        (owner.name == session || owner.kind == LeaseKind::Session)
            && !registry.foreign_job(root_id, session, &mut keep)
    })
}

/// The holder of `root_id` ended. The lock moves into the next dependent's slot,
/// never closed and reopened, so the folder has a holder at every instant; with
/// nobody waiting it is closed here.
pub(super) fn give_up(root_id: &str, lock: Option<LockHandle>) {
    let mut keep = Vec::new();
    let mut registry = registry();
    if let Some(lock) = lock {
        while let Some(dependent) = registry.next_dependent(root_id) {
            let Some(cell) = dependent.slot.upgrade() else {
                continue;
            };
            keep.push(Arc::clone(&cell));
            let mut slot = cell.lock().unwrap_or_else(PoisonError::into_inner);
            // A run whose slot no longer holds its own dependent lease has
            // given the folder up: the next one is asked.
            if slot.as_ref().is_some_and(InPlaceLease::is_dependent) {
                let live = slot.as_mut().and_then(|own| own.live.take());
                *slot = Some(InPlaceLease::holder(root_id, lock));
                if let Some(held) = slot.as_mut() {
                    held.live = live;
                }
                let name = match dependent.kind {
                    LeaseKind::Session => &dependent.name,
                    LeaseKind::Job => &dependent.job,
                };
                registry.lease(root_id, name, dependent.kind);
                return;
            }
        }
        drop(lock);
    }
    registry.owners.remove(root_id);
    #[cfg(unix)]
    registry.released.insert(root_id.to_owned());
}

/// Takes this process's record that it gave `root_id` up and has not leased it
/// again, so the first read after a release can ride out a child's inherited
/// copy of the descriptor.
#[cfg(unix)]
pub(super) fn take_release(root_id: &str) -> bool {
    registry().released.remove(root_id)
}

/// Whether this process itself holds `root_id`'s lease.
pub(crate) fn leased_here(root_id: &str) -> bool {
    registry().owners.contains_key(root_id)
}

/// The name this process holds `root_id`'s lease under, if it holds it: the
/// session the lease names, or the job that took it.
#[cfg(all(test, unix))]
pub(crate) fn lease_owner(root_id: &str) -> Option<String> {
    registry()
        .owners
        .get(root_id)
        .map(|owner| owner.name.clone())
}

impl super::CodingApplication {
    /// Who holds this application's folder right now: `Some(true)` a run of
    /// this process, `Some(false)` somebody else, `None` nobody, or a lease
    /// that could not be read.
    pub(crate) fn folder_held(&self) -> Option<bool> {
        let root_id = self.root.local()?.id().as_repository_id().as_str();
        match super::in_place_lease::leased(&self.state_root, root_id) {
            Ok(true) => Some(leased_here(root_id)),
            Ok(false) | Err(_) => None,
        }
    }
}
