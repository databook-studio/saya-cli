//! `session/delete`: a chat and what belongs only to it, through the same
//! operation `saya sessions delete` uses. A chat open here is closed first.
//! Deleting a chat that is not there is not an error.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::UNIX_EPOCH;

use saya_harness::runner::RunStatus;
use saya_store::{FsSessionStore, MAX_SESSION_BYTES, RedactedSession};
use serde_json::{Value, json};

use super::server::Server;
use super::session::Session;
use super::updates::one_line;
use super::wire::{self, INTERNAL_ERROR, INVALID_PARAMS};
use crate::commands::coding::job_records;
use crate::commands::saved_sessions::{
    DeleteOutcome, delete_saved_session, unapplied_worker, unforced,
};

/// The codes of a refusal a person can do something about.
const REFUSED: i64 = -32002;
const RUNNING: &str = "running";
const UNAPPLIED: &str = "unappliedChanges";
const PENDING: &str = "pending";

fn running(id: &Value) -> String {
    let words = "something is still running in this chat; stop it, then delete";
    wire::error_because(id, REFUSED, words, RUNNING)
}

fn unapplied(id: &Value) -> String {
    let words = "a worker of this chat holds changes that were not applied; apply them, \
                 or delete them with the chat";
    wire::error_because(id, REFUSED, words, UNAPPLIED)
}

/// Whether a turn, a background command or a helper is at work in `session`.
fn at_work(session: &Session) -> bool {
    let commands = session.job_runs().is_some_and(|runs| {
        runs.view()
            .iter()
            .any(|run| run.status == RunStatus::Running)
    });
    let helpers = session
        .run_job()
        .ok()
        .flatten()
        .is_some_and(|job| job.background_running() > 0);
    session.busy.get() || commands || helpers
}

fn answer(id: &Value, outcome: DeleteOutcome) -> String {
    match outcome {
        DeleteOutcome::Deleted | DeleteOutcome::NoSuchSession => wire::response(id, json!({})),
        DeleteOutcome::Pending { remaining } => {
            let words = format!(
                "the chat is not fully deleted: {remaining} of its files could not be removed. \
                 Saya tries again when it next starts; delete it again to try now"
            );
            wire::error_because(id, REFUSED, &words, PENDING)
        }
        DeleteOutcome::Live { .. } | DeleteOutcome::LiveRun { .. } => running(id),
        DeleteOutcome::UnappliedChanges { .. } => unapplied(id),
        DeleteOutcome::InvalidId | DeleteOutcome::CurrentSession => {
            wire::error(id, INVALID_PARAMS, "not a session id")
        }
        DeleteOutcome::Failed(why) => wire::error(id, INTERNAL_ERROR, &one_line(&why)),
    }
}

impl Server {
    pub(super) fn jobs_root(&self) -> PathBuf {
        let stated = self.settings.state_root.clone();
        stated.unwrap_or_else(job_records::root)
    }

    pub(super) fn delete_session(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let Some(name) = params.get("sessionId").and_then(Value::as_str) else {
            return Some(wire::error(id, INVALID_PARAMS, "sessionId is required"));
        };
        let force = match params.pointer("/_meta/saya/force") {
            None => false,
            Some(Value::Bool(force)) => *force,
            Some(_) => return Some(wire::error(id, INVALID_PARAMS, "force is true or false")),
        };
        // A helper's record is the helper's while its chat is at work.
        let parent = self.children.borrow().get(name).cloned();
        let parent = parent.and_then(|parent| self.sessions.borrow().get(&parent).cloned());
        if parent.is_some_and(|parent| at_work(&parent)) {
            return Some(running(id));
        }
        let open = self.sessions.borrow().get(name).cloned();
        if open.as_deref().is_some_and(at_work) {
            return Some(running(id));
        }
        let (server, id, name) = (Rc::clone(self), id.clone(), name.to_owned());
        let (sessions_root, jobs_root) = (self.settings.session_dir.clone(), self.jobs_root());
        // Taken out here, before anything waits: no prompt can reach it now.
        if let Some(session) = &open {
            let job = session.record.borrow().run().map(|run| run.job.clone());
            let held = job.is_some_and(|job| unapplied_worker(&jobs_root, &job));
            if held && !force {
                return Some(unapplied(&id));
            }
            self.sessions.borrow_mut().remove(&name);
        }
        self.answering(id.clone(), None, async move |reply| {
            if let Some(session) = open
                && session.close().await.is_err()
            {
                server.sessions.borrow_mut().insert(name, session);
                reply.send(running(&id)).await;
                return;
            }
            server.children.borrow_mut().remove(&name);
            let outcome = tokio::task::spawn_blocking(move || {
                remove(&sessions_root, &jobs_root, &name, force)
            })
            .await
            .unwrap_or_else(|_| DeleteOutcome::Failed("the delete did not finish".into()));
            reply.send(answer(&id, outcome)).await;
        });
        None
    }
}

/// The chats whose delete has not finished and whose record is still there,
/// with when each was last written.
pub(super) fn unfinished(sessions_root: &Path) -> Vec<(u128, RedactedSession)> {
    let pending = FsSessionStore::new(sessions_root).pending_deletions();
    pending
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| {
            // Read plainly: the store hides a record that is being deleted.
            let path = sessions_root.join(format!("{id}.json"));
            let metadata = std::fs::symlink_metadata(&path).ok()?;
            if !metadata.is_file() || metadata.len() > MAX_SESSION_BYTES as u64 {
                return None;
            }
            let record = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
            let since = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            Some((since.as_millis(), record))
        })
        .collect()
}

/// Finishes the deletes an earlier run could not. Whether changes nobody
/// applied may go was settled when the delete began.
pub(super) fn finish_pending(sessions_root: &Path, jobs_root: &Path) {
    job_records::sweep(jobs_root);
    let pending = FsSessionStore::new(sessions_root).pending_deletions();
    for id in pending.unwrap_or_default() {
        // Forced, as it was first allowed, unless that first look was cut short.
        let force = !unforced(jobs_root, &id);
        let _ = remove(sessions_root, jobs_root, &id, force);
    }
}

fn remove(sessions_root: &Path, jobs_root: &Path, id: &str, force: bool) -> DeleteOutcome {
    let store = FsSessionStore::new(sessions_root);
    delete_saved_session(&store, sessions_root, jobs_root, id, None, force)
}
