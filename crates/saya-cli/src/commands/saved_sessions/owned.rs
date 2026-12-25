//! Everything kept for a chat outside its saved record: the jobs its runs
//! opened, its writing workers' jobs, and what each job wrote. A chat's job
//! states origin `session` and names the chat, which is how one no record
//! links is still found.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use saya_store::{FsSessionStore, Relatives, RunLink, SqliteStateStore};
use saya_types::JobId;

use super::{DeleteOutcome, related, run_link};
use crate::commands::coding::job_records;

/// The most job folders one look reads.
const MAX_JOBS: usize = 4096;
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

/// Every job folder that names `chat`.
pub(super) fn named_for(jobs_root: &Path, chat: &str) -> Vec<JobId> {
    let Ok(entries) = std::fs::read_dir(jobs_root) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .take(MAX_JOBS)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .filter(|name| chat_of(jobs_root, name).as_deref() == Some(chat))
        .filter_map(|name| JobId::parse(&name).ok())
        .collect()
}

/// Chats that jobs name but that are not saved in `store`: what a delete by
/// an earlier version left. Only reported; a chat kept in another sessions
/// folder would look the same, so naming one is the person's decision.
pub(super) fn leftovers(
    store: &FsSessionStore,
    sessions_root: &Path,
    jobs_root: &Path,
) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(jobs_root) else {
        return Vec::new();
    };
    let pending = store.pending_deletions().unwrap_or_default();
    let chats: BTreeSet<String> = entries
        .filter_map(Result::ok)
        .take(MAX_JOBS)
        .filter_map(|entry| chat_of(jobs_root, &entry.file_name().into_string().ok()?))
        .collect();
    chats
        .into_iter()
        .filter(|chat| {
            // A record that links the job still uses it.
            let kept = store.relatives(chat).is_ok_and(|related| {
                named_for(jobs_root, chat)
                    .iter()
                    .all(|job| related.linked_elsewhere.contains(job.as_str()))
            });
            !kept
                && !pending.contains(chat)
                && !sessions_root.join(chat).exists()
                && matches!(store.stored_capacity(chat), Ok(None))
        })
        .collect()
}

/// The jobs deleting chat `id` takes, or why nothing may be deleted.
pub(super) fn jobs(
    store: &FsSessionStore,
    jobs_root: &Path,
    id: &str,
    link: Option<RunLink>,
    related: &Relatives,
    force: bool,
) -> Result<Vec<JobId>, DeleteOutcome> {
    let chats: BTreeSet<&str> = std::iter::once(id)
        .chain(related.children.iter().map(String::as_str))
        .collect();
    let mut taken: BTreeSet<String> = chats
        .iter()
        .flat_map(|chat| named_for(jobs_root, chat))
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
    let workers = related::workers(jobs_root, &jobs, force)?;
    // Workers first: the chat's job is what names them.
    jobs.splice(0..0, workers);
    Ok(jobs)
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
