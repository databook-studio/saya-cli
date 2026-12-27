//! The shared saved-session operations: bounded listing through the
//! store's own history paging, and deletion through the harness lifecycle
//! owner — the same owner the interactive session holds its lock with.

use super::{DeleteOutcome, LISTING_BOUND, SessionListing, SessionRow, owned};
use crate::commands::coding::job_records;
use saya_harness::HarnessError;
use saya_store::{
    DeleteStatus, FsSessionStore, MAX_SESSION_BYTES, MAX_SESSION_HISTORY_PAGE_SIZE,
    RedactedSession, RunLink, SessionHistoryCursor, SessionHistoryQuery, SessionStore, StoreError,
};
use std::path::Path;
use std::{fs::symlink_metadata, time::UNIX_EPOCH};

/// Lists saved sessions newest-first, walking every history page up to
/// [`LISTING_BOUND`] rows; beyond it the outcome says more exist. Sessions
/// with a pending-deletion tombstone are hidden from the rows and named by
/// the store's pending list instead.
pub(crate) async fn list_sessions(store: &FsSessionStore) -> Result<SessionListing, StoreError> {
    let mut rows: Vec<SessionRow> = Vec::new();
    let mut more = false;
    let mut query = SessionHistoryQuery::first_page(MAX_SESSION_HISTORY_PAGE_SIZE)?;
    loop {
        let page = store.history(query.clone()).await?;
        let next_query = query.next_page(&page);
        for entry in page.entries {
            // A record that vanished between the page read and this size
            // check does not exist; it is not listed.
            let Some(capacity) = store.stored_capacity(&entry.id)? else {
                continue;
            };
            let folder = store
                .load(&entry.id)
                .await
                .ok()
                .flatten()
                .and_then(|record| record.workspace_root);
            rows.push(SessionRow {
                id: entry.id,
                size_bytes: capacity.used_bytes,
                status: capacity.status,
                modified_unix_ms: entry.modified_unix_ms,
                folder,
            });
        }
        match next_query {
            Some(_) if rows.len() >= LISTING_BOUND => {
                more = true;
                break;
            }
            Some(next) => query = next,
            None => break,
        }
    }
    let pending = store.pending_deletions()?;
    Ok(SessionListing {
        rows,
        pending,
        more,
    })
}

/// The newest `limit` saved sessions `keep` accepts after `after`, each with
/// its record and modification stamp, and the cursor to go on from when more
/// may follow. A record is loaded once, to be judged, and no record is read
/// after the last one taken; at most [`LISTING_BOUND`] are judged in one call.
pub(crate) async fn newest_sessions(
    store: &FsSessionStore,
    after: Option<SessionHistoryCursor>,
    limit: usize,
    keep: impl Fn(&RedactedSession) -> bool,
) -> Result<(Vec<(u128, RedactedSession)>, Option<SessionHistoryCursor>), StoreError> {
    let mut taken = Vec::new();
    let mut judged = 0;
    let mut last = after.clone();
    let mut query = SessionHistoryQuery::first_page(MAX_SESSION_HISTORY_PAGE_SIZE)?;
    if let Some(after) = after {
        query = query.after(after);
    }
    loop {
        let page = store.history(query.clone()).await?;
        let next_query = query.next_page(&page);
        for (at, entry) in page.entries.iter().enumerate() {
            if taken.len() == limit || judged == LISTING_BOUND {
                return Ok((taken, last));
            }
            judged += 1;
            // A record that vanished or cannot be read is not offered.
            let record = store.load(&entry.id).await.ok().flatten();
            if let Some(record) = record.filter(|record| keep(record)) {
                taken.push((entry.modified_unix_ms, record));
            }
            last = page.cursor_after(at);
        }
        let Some(next) = next_query else {
            return Ok((taken, None));
        };
        query = next;
    }
}

const LOOK_CUT_SHORT: &str =
    "could not look through every job folder in time; nothing was deleted, try again";

/// Deletes one saved session, and what belongs only to it, through the harness lifecycle owner:
/// its record, state directory, staged temps, and quarantined copies, and —
/// when the record links the session's own finished run — the job that run is
/// on, through [`job_records::delete_records`].
///
/// Nothing is touched for an absent or invalid id, a live session, a job whose
/// folder lease a live process still holds, or the calling session itself; the
/// slash surface passes its own id as `current_session_id` so a session cannot
/// delete itself underneath its owner.
pub(crate) fn delete_saved_session(
    store: &FsSessionStore,
    sessions_root: &Path,
    jobs_root: &Path,
    id: &str,
    current_session_id: Option<&str>,
    force: bool,
) -> DeleteOutcome {
    if current_session_id.is_some_and(|current| current == id) {
        return DeleteOutcome::CurrentSession;
    }
    if !is_path_safe(id) {
        return DeleteOutcome::InvalidId;
    }
    // The harness creates `<sessions>/<id>/` transiently when absent, so a
    // typo must be caught first: a session exists only when the store has
    // its record or its state directory — or when its deletion is pending,
    // so the same command can finish it. A tombstone-only leftover (record
    // and dir already gone, tombstone kept because its own removal failed
    // or a crash landed between steps) must stay retryable, never wedged
    // behind "no saved session". Nothing below runs for an absent id with
    // no tombstone — no directory is conjured, no tombstone is written.
    // Every delete finishes what an earlier one stopped part-way through.
    job_records::sweep(jobs_root);
    if spelled_otherwise(sessions_root, id) {
        return DeleteOutcome::NoSuchSession;
    }
    let mut exists = match store.stored_capacity(id) {
        Ok(Some(_)) => true,
        Ok(None) => symlink_metadata(sessions_root.join(id))
            .map(|meta| meta.is_dir())
            .unwrap_or(false),
        Err(error) => return DeleteOutcome::Failed(error.to_string()),
    };
    if !exists {
        match store.pending_deletions() {
            Ok(pending) => exists = pending.iter().any(|pending_id| pending_id == id),
            Err(error) => return DeleteOutcome::Failed(error.to_string()),
        }
    }
    // A delete by an earlier version left the chat's jobs behind: naming the
    // chat again takes them.
    if !exists && owned::interrupted(jobs_root, &[id]) == 0 {
        let look = owned::look(jobs_root, |chat| chat == id);
        if look.named.is_empty() {
            return match look.complete {
                // An earlier version left the chat's id in the spending record.
                true if crate::spending::forget_left(id) => DeleteOutcome::Deleted,
                true => DeleteOutcome::NoSuchSession,
                false => DeleteOutcome::Failed(LOOK_CUT_SHORT.to_owned()),
            };
        }
    }
    // What goes is settled before anything is removed: a run that is still
    // open refuses the whole delete.
    let related = match store.relatives(id) {
        Ok(related) => related,
        Err(error) => return DeleteOutcome::Failed(error.to_string()),
    };
    let link = stored_link(sessions_root, id);
    let chosen = match owned::jobs(store, jobs_root, id, link, &related, force) {
        Ok(chosen) => chosen,
        Err(refused) => return refused,
    };
    if let Err(error) = owned::set_unforced(jobs_root, id, !chosen.complete && !force) {
        return DeleteOutcome::Failed(error.to_string());
    }
    // What the chats cost stays in its day and month; their ids go. A record
    // that cannot be reached now is no reason to keep the chat's own files: the
    // tombstones are written again instead, and the next try comes back to it.
    let spending_left = std::cell::Cell::new(false);
    let mut chats = vec![id.to_owned()];
    chats.extend(related.children.iter().cloned());
    let deleted = saya_harness::session_lifecycle::delete_session_with(
        store,
        sessions_root,
        id,
        &related.children,
        || {
            // A look cut short has not seen what else is the chat's, or
            // what would refuse this: nothing goes until one is complete.
            if !chosen.complete {
                return 1;
            }
            let left = !crate::spending::forget_chats(&crate::spending::record_path(), &chats);
            spending_left.set(left);
            let named: Vec<&str> = chats.iter().map(String::as_str).collect();
            owned::erase(jobs_root, &chosen.jobs).max(owned::interrupted(jobs_root, &named))
        },
    );
    match deleted {
        Ok(DeleteStatus::Complete) if spending_left.get() => {
            for chat in &chats {
                if let Err(error) = store.begin_delete(chat) {
                    return DeleteOutcome::Failed(error.to_string());
                }
            }
            DeleteOutcome::Pending { remaining: 1 }
        }
        Ok(DeleteStatus::Complete) => DeleteOutcome::Deleted,
        Ok(DeleteStatus::Pending { remaining }) => DeleteOutcome::Pending { remaining },
        Err(HarnessError::LockHeld { pid }) => DeleteOutcome::Live { pid },
        Err(error) => DeleteOutcome::Failed(error.to_string()),
    }
}

/// Whether the sessions folder holds `id` only in another letter case: a disk
/// that ignores case would act on that chat's files under the wrong name.
fn spelled_otherwise(sessions_root: &Path, id: &str) -> bool {
    let names: Vec<String> = std::fs::read_dir(sessions_root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    let record = format!("{id}.json");
    !names.iter().any(|name| name == id || *name == record)
        && names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(id) || name.eq_ignore_ascii_case(&record))
}

/// The run link a saved record carries, read before anything is removed, and
/// read plainly: a record the store cannot parse is quarantined by the store's
/// own load, and a delete must never move a record it is about to delete. A
/// record that cannot be read links no job — a delete acts on what it can
/// prove, never on a guess about a job.
fn stored_link(sessions_root: &Path, id: &str) -> Option<RunLink> {
    let path = sessions_root.join(format!("{id}.json"));
    let metadata = symlink_metadata(&path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_SESSION_BYTES as u64 {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    serde_json::from_slice::<RedactedSession>(&bytes).ok()?.run
}

/// The store's own id rule (the same shape `session_paths` guards):
/// filename-safe relative names only.
pub(super) fn is_path_safe(id: &str) -> bool {
    !(id.is_empty() || id.contains('/') || id.contains('\\') || id == "." || id == "..")
}

/// The current unix time in milliseconds, 0 if the clock is before the
/// epoch.
pub(crate) fn unix_ms_now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0)
}
