//! Listing the folder's sessions and closing one.
//!
//! `session/list` reads the records `saya --resume` sees, through the same
//! listing operation: a session whose deletion is pending is not offered, and
//! taking one back (`session/load`) claims it through the same tombstone and
//! lock gate as every surface. `session/close` ends a session cleanly.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use saya_store::{FsSessionStore, SessionStore};
use serde_json::{Value, json};

use super::record::title;
use super::server::Server;
use super::updates::one_line;
use super::wire::{self, BUSY, INTERNAL_ERROR, INVALID_PARAMS};
use crate::commands::saved_sessions::list_sessions;

/// The most sessions one listing returns, newest first. There is no next page:
/// older sessions are `saya --resume`'s to list.
const LISTED: usize = 50;

/// A folder as comparisons see it: resolved when it exists.
fn resolved(path: &str) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path))
}

fn stamp(modified_unix_ms: u128) -> Option<String> {
    let millis = i64::try_from(modified_unix_ms).ok()?;
    let moment = chrono::DateTime::from_timestamp_millis(millis)?;
    Some(moment.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

impl Server {
    /// `session/list`: the sessions recorded for a folder (the one stated, or
    /// the process's own), newest first, at most [`LISTED`].
    pub(super) fn list_sessions(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        if params.get("cursor").is_some_and(|cursor| !cursor.is_null()) {
            return invalid("cursor is not a cursor this agent issued");
        }
        let folder = match params.get("cwd") {
            None | Some(Value::Null) => std::env::current_dir().ok(),
            Some(Value::String(cwd)) if std::path::Path::new(cwd).is_absolute() => {
                Some(resolved(cwd))
            }
            Some(_) => return invalid("cwd must be an absolute path"),
        };
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let store = FsSessionStore::new(&server.settings.session_dir);
            let frame = match list_sessions(&store).await {
                Err(error) => wire::error(&id, INTERNAL_ERROR, &one_line(&error.to_string())),
                Ok(listing) => {
                    let mut rows = Vec::new();
                    let here = listing.rows.into_iter().filter(|row| {
                        folder.as_deref().is_none_or(|want| {
                            row.folder
                                .as_deref()
                                .is_some_and(|have| resolved(have) == want)
                        })
                    });
                    for row in here.take(LISTED) {
                        let record = store.load(&row.id).await.ok().flatten();
                        let mut info = json!({
                            "sessionId": row.id,
                            "cwd": row.folder.clone().unwrap_or_default(),
                        });
                        if let Some(title) = record.as_ref().and_then(|record| title(&record.turns))
                        {
                            info["title"] = json!(title);
                        }
                        if let Some(parent) = record.as_ref().and_then(super::children::parent_of) {
                            info["_meta"] = json!({"saya": {"parentSessionId": parent}});
                        }
                        if let Some(updated) = stamp(row.modified_unix_ms) {
                            info["updatedAt"] = json!(updated);
                        }
                        rows.push(info);
                    }
                    wire::response(&id, json!({ "sessions": rows }))
                }
            };
            server.out.send(frame).await;
        });
        None
    }

    /// `session/close`: the turn in flight is cancelled (as `session/cancel`
    /// does), the run and the record's lock are released, and the session's
    /// state is dropped. Later requests to the id are not found. A turn that
    /// does not stop within the wait answers an error instead: the session
    /// stays open, listed and locked, and the close can be asked again.
    pub(super) fn close_session(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        // A child loaded for reading has no run: closing it forgets it.
        if let Some(name) = params.get("sessionId").and_then(Value::as_str)
            && self.children.borrow_mut().remove(name).is_some()
        {
            return Some(wire::response(id, json!({})));
        }
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let gated = || {
                let gate = server.settings.close_gate.as_ref();
                gate.is_some_and(|open| !open.load(Ordering::Acquire))
            };
            if session.busy.get() {
                session.cancel().await;
            }
            let ended = async {
                while session.busy.get() || gated() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            };
            let settled = tokio::time::timeout(server.settings.close_wait, ended)
                .await
                .is_ok();
            // A turn that has not stopped is never closed under: the run, the
            // record's lock and the session stay as they are.
            let closed = if settled {
                session.close().await
            } else {
                Err("the turn did not stop".to_owned())
            };
            let frame = match closed {
                Ok(()) => {
                    server.sessions.borrow_mut().remove(&session.id);
                    wire::response(&id, json!({}))
                }
                Err(_) => wire::error(
                    &id,
                    BUSY,
                    "the turn did not stop, so the session is still open",
                ),
            };
            server.out.send(frame).await;
        });
        None
    }
}
