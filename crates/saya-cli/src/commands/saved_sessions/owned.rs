//! Everything kept for a chat outside its saved record: the jobs its runs
//! opened, its writing workers' jobs, and what each job wrote. A chat's job
//! states origin `session` and names the chat, which is how one no record
//! links is still found.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use saya_store::{FsSessionStore, Relatives, RunLink, SqliteStateStore};
use saya_types::JobId;

use super::{DeleteOutcome, related, run_link};
use crate::commands::coding::job_records::{self, owner};
use crate::commands::coding::job_scan;

/// The most jobs one look keeps; past this it says it is not complete.
const MAX_KEPT: usize = 65_536;
/// Marks a pending delete whose first look was not complete and which was not
/// forced: finishing it may not drop changes nobody has seen.
const UNFORCED: &str = ".unforced-";
/// A job's request is bounded where it is written.
const MAX_REQUEST_BYTES: u64 = 64 * 1024;

/// The chat a session's job says it belongs to.
fn chat_of(jobs_root: &Path, job: &str) -> Option<String> {
    let path = jobs_root.join(job).join("request.json");
    let metadata = std::fs::symlink_metadata(&path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_REQUEST_BYTES {
        return None;
    }
    let request: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    if request.get("origin")?.as_str()? != "session" {
        return None;
    }
    let chat = request.get("task")?.as_str()?.strip_prefix("session ")?;
    Some(chat.to_owned())
}

/// What one look through every job folder found.
#[derive(Default)]
pub(super) struct Look {
    /// The jobs of each chat asked about.
    pub(super) named: BTreeMap<String, Vec<JobId>>,
    /// Each writing worker's job, with the job it works for.
    writers: Vec<(JobId, String)>,
    /// Whether every folder was looked at.
    pub(super) complete: bool,
}

pub(super) fn look(jobs_root: &Path, wanted: impl Fn(&str) -> bool) -> Look {
    let mut look = Look::default();
    let mut kept = 0;
    look.complete = job_scan::each(jobs_root, |name| {
        let Ok(job) = JobId::parse(name) else {
            return true;
        };
        if let Some(owner) = owner::owner_of(jobs_root, &job) {
            look.writers.push((job.clone(), owner));
            kept += 1;
        }
        if let Some(chat) = chat_of(jobs_root, name).filter(|chat| wanted(chat)) {
            look.named.entry(chat).or_default().push(job);
            kept += 1;
        }
        kept <= MAX_KEPT
    });
    look
}

/// Chats that jobs name but that are not saved in `store`: what a delete by
/// an earlier version left. Only reported; a chat kept in another sessions
/// folder would look the same, so naming one is the person's decision. The
/// flag says whether every job folder was looked at.
pub(super) fn leftovers(
    store: &FsSessionStore,
    sessions_root: &Path,
    jobs_root: &Path,
) -> (Vec<String>, bool) {
    let pending = store.pending_deletions().unwrap_or_default();
    let look = look(jobs_root, |_| true);
    // Every saved record's job links, read once: no record bears this id.
    let linked = store.relatives("").unwrap_or_default().linked_elsewhere;
    let left = look
        .named
        .into_iter()
        .filter(|(chat, jobs)| {
            // A record that links the job still uses it.
            !jobs.iter().all(|job| linked.contains(job.as_str()))
                && !pending.contains(chat)
                && !sessions_root.join(chat).exists()
                && matches!(store.stored_capacity(chat), Ok(None))
        })
        .map(|(chat, _)| chat)
        .collect();
    (left, look.complete)
}

/// What deleting a chat takes: nothing is to be removed unless the look that
/// found it was complete.
pub(super) struct Chosen {
    pub(super) jobs: Vec<JobId>,
    pub(super) complete: bool,
}

/// Records, or clears, that finishing the delete of `id` may not force it.
pub(super) fn set_unforced(jobs_root: &Path, id: &str, unforced: bool) -> std::io::Result<()> {
    let path = jobs_root.join(format!("{UNFORCED}{id}"));
    if unforced {
        return std::fs::write(path, "");
    }
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub(crate) fn unforced(jobs_root: &Path, id: &str) -> bool {
    jobs_root.join(format!("{UNFORCED}{id}")).exists()
}

/// The jobs deleting chat `id` takes, or why nothing may be deleted.
pub(super) fn jobs(
    store: &FsSessionStore,
    jobs_root: &Path,
    id: &str,
    link: Option<RunLink>,
    related: &Relatives,
    force: bool,
) -> Result<Chosen, DeleteOutcome> {
    let chats: BTreeSet<&str> = std::iter::once(id)
        .chain(related.children.iter().map(String::as_str))
        .collect();
    let look = look(jobs_root, |chat| chats.contains(chat));
    let mut taken: BTreeSet<String> = look
        .named
        .values()
        .flatten()
        .map(|job| job.as_str().to_owned())
        .collect();
    let facts = link
        .as_ref()
        .map(|link| job_records::facts(jobs_root, &link.job))
        .unwrap_or_default();
    match run_link::decide(link.as_ref(), facts) {
        run_link::LinkedRun::Refused { job } => return Err(live(job.as_str())),
        // A record can name a job another chat opened: that one is the other
        // chat's while it is still saved.
        run_link::LinkedRun::Delete { job } => {
            let others = chat_of(jobs_root, job.as_str()).is_some_and(|chat| {
                !chats.contains(chat.as_str())
                    && store.stored_capacity(&chat).ok().flatten().is_some()
            });
            if !others {
                taken.insert(job.as_str().to_owned());
            }
        }
        run_link::LinkedRun::None | run_link::LinkedRun::Keep { .. } => {}
    }
    taken.retain(|job| !related.linked_elsewhere.contains(job));
    let mut jobs: Vec<JobId> = taken
        .iter()
        .filter_map(|job| JobId::parse(job).ok())
        .collect();
    if let Some(job) = jobs
        .iter()
        .find(|job| job_records::facts(jobs_root, job).lease_held)
    {
        return Err(live(job.as_str()));
    }
    let mut writers: Vec<JobId> = look
        .writers
        .into_iter()
        .filter(|(_, owner)| jobs.iter().any(|job| job.as_str() == owner))
        .map(|(writer, _)| writer)
        .collect();
    writers.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    let workers = related::workers(jobs_root, writers, force)?;
    // Workers first: the chat's job is what names them.
    jobs.splice(0..0, workers);
    Ok(Chosen {
        jobs,
        complete: look.complete,
    })
}

fn live(job: &str) -> DeleteOutcome {
    DeleteOutcome::LiveRun {
        job: job.to_owned(),
    }
}

/// How many of the jobs of `chats` were renamed for removal and are still
/// there. A chat's job is named for it, or for it and a re-opening.
pub(super) fn interrupted(jobs_root: &Path, chats: &[&str]) -> usize {
    job_records::unfinished(jobs_root)
        .iter()
        .filter(|job| {
            chats.iter().any(|chat| {
                job.strip_prefix(chat)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with("-p"))
            })
        })
        .count()
}

/// Removes each job's checkouts, snapshot, apply-back journal, database rows
/// and records; returns how many jobs could not be fully removed.
pub(super) fn erase(jobs_root: &Path, jobs: &[JobId]) -> usize {
    jobs.iter()
        .filter(|job| erase_one(jobs_root, job).is_err())
        .count()
}

/// The records go last: they are what says which chat a job belonged to, so a
/// retry after a failure still finds it.
fn erase_one(jobs_root: &Path, job: &JobId) -> Result<(), ()> {
    let database = database(jobs_root);
    if database.is_file() {
        let checkouts = on_database(&database, async |store| {
            store.coding_job_checkouts(job).await
        })?;
        for checkout in checkouts {
            if JobId::parse(&checkout).is_ok() {
                remove(&jobs_root.join("worktrees").join(&checkout))?;
            }
        }
    }
    remove(&jobs_root.join("snapshots").join(job.as_str()))?;
    remove(&jobs_root.join("apply-back").join(job.as_str()))?;
    if database.is_file() {
        on_database(&database, async |store| store.erase_coding_job(job).await)?;
    }
    if job_records::delete_records(jobs_root, job).is_ok() {
        return Ok(());
    }
    // A folder wider than one pass reads takes more: the sweep makes them.
    job_records::sweep(jobs_root);
    let gone = !jobs_root.join(job.as_str()).exists()
        && !(job_records::unfinished(jobs_root).iter()).any(|left| left == job.as_str());
    gone.then_some(()).ok_or(())
}

fn remove(folder: &Path) -> Result<(), ()> {
    match std::fs::symlink_metadata(folder) {
        Ok(metadata) if metadata.is_dir() => std::fs::remove_dir_all(folder).map_err(|_| ()),
        Ok(_) => std::fs::remove_file(folder).map_err(|_| ()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(()),
    }
}

/// The state database that goes with a jobs folder: the one the program uses,
/// or, for a folder stated apart, the one beside it.
fn database(jobs_root: &Path) -> PathBuf {
    if jobs_root == job_records::root() {
        return crate::state_path::state_db_path();
    }
    jobs_root
        .parent()
        .map_or_else(PathBuf::new, |parent| parent.join("state.sqlite3"))
}

/// Runs one store call from any caller: a delete is reached both from inside
/// the async runtime and from outside one.
fn on_database<T: Send>(
    database: &Path,
    call: impl AsyncFnOnce(SqliteStateStore) -> Result<T, saya_store::StoreError> + Send,
) -> Result<T, ()> {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| ())?;
                runtime
                    .block_on(call(SqliteStateStore::new(database)))
                    .map_err(|_| ())
            })
            .join()
            .unwrap_or(Err(()))
    })
}
