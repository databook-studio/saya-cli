//! Listing the recorded sessions and closing one.
//!
//! `session/list` reads the records `saya --resume` sees, through the
//! saved-session operations: a session whose deletion is pending is not offered, and
//! taking one back (`session/load`) claims it through the same tombstone and
//! lock gate as every surface. `session/close` ends a session cleanly,
//! and so does the end of input for every session.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use saya_store::{FsSessionStore, RedactedSession, SessionHistoryCursor};
use serde_json::{Value, json};

use super::server::Server;
use super::session::Session;
use super::titles;
use super::updates::one_line;
use super::uri::{Platform, host_path};
use super::wire::{self, BUSY, INTERNAL_ERROR, INVALID_PARAMS};
use crate::commands::saved_sessions::newest_sessions;

/// The most sessions one page of a listing returns, newest first.
const LISTED: usize = 50;

/// A folder as comparisons see it: resolved when it exists.
fn resolved(path: &str) -> PathBuf {
    // A folder that is gone still matches in either spelling.
    std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(host_path(path, Platform::HOST)))
}

pub(super) fn stamp(modified_unix_ms: u128) -> Option<String> {
    let millis = i64::try_from(modified_unix_ms).ok()?;
    let moment = chrono::DateTime::from_timestamp_millis(millis)?;
    Some(moment.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

/// One listed session, in the fields the schema defines.
fn row(server: &Server, (modified_unix_ms, record): &(u128, RedactedSession)) -> Value {
    let mut info = json!({
        "sessionId": record.id,
        "cwd": host_path(record.workspace_root.as_deref().unwrap_or_default(), Platform::HOST),
    });
    if let Some(title) = titles::of_record(record) {
        info["title"] = json!(title);
    }
    if let Some(parent) = super::children::parent_of(record) {
        let live = server.runs_helper(&record.id);
        info["_meta"] = json!({"saya": super::children::meta(record, parent, live)});
    }
    if let Some(updated) = stamp(*modified_unix_ms) {
        info["updatedAt"] = json!(updated);
    }
    info
}

impl Server {
    /// Whether a session open here is running the helper of child session `id`.
    pub(super) fn runs_helper(&self, id: &str) -> bool {
        let sessions = self.sessions.borrow();
        sessions
            .values()
            .any(|session| session.children.is_running(id))
    }

    /// `session/list`: the recorded sessions, newest first, a page of at most
    /// [`LISTED`] with `nextCursor` when more follow: of the folder `cwd` states, or of every folder without one.
    pub(super) fn list_sessions(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let after = match params.get("cursor") {
            None | Some(Value::Null) => None,
            Some(cursor) => {
                let parsed = cursor.as_str().and_then(SessionHistoryCursor::parse);
                match parsed {
                    Some(parsed) => Some(parsed),
                    None => return invalid("cursor is not a cursor this agent issued"),
                }
            }
        };
        let folder = match params.get("cwd") {
            None | Some(Value::Null) => None,
            Some(Value::String(cwd)) if Path::new(cwd).is_absolute() => Some(resolved(cwd)),
            Some(_) => return invalid("cwd must be an absolute path"),
        };
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let store = FsSessionStore::new(&server.settings.session_dir);
            let listable = |record: &RedactedSession| {
                record.workspace_root.as_deref().is_some_and(|have| {
                    match folder.as_deref() {
                        Some(want) => resolved(have) == want,
                        // `session/load` needs an existing folder, so a
                        // session without one cannot be taken back.
                        None => Path::new(have).is_dir(),
                    }
                })
            };
            // A delete that is not finished stays in view, on the first page.
            let unfinished = match after {
                None => super::delete::unfinished(&server.settings.session_dir),
                Some(_) => Vec::new(),
            };
            let unfinished: Vec<Value> = (unfinished.iter())
                .filter(|(_, record)| listable(record))
                .map(|chat| {
                    let mut info = row(&server, chat);
                    info["_meta"]["saya"]["pendingDelete"] = json!(true);
                    info
                })
                .collect();
            let listed = newest_sessions(&store, after, LISTED, listable);
            let frame = match listed.await {
                Err(error) => wire::error(&id, INTERNAL_ERROR, &one_line(&error.to_string())),
                Ok((sessions, next)) => {
                    let rows: Vec<Value> = unfinished
                        .into_iter()
                        .chain(sessions.iter().map(|chat| row(&server, chat)))
                        .collect();
                    let mut listed = json!({ "sessions": rows });
                    if let Some(next) = next {
                        listed["nextCursor"] = json!(next.encode());
                    }
                    wire::response(&id, listed)
                }
            };
            reply.send(frame).await;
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
        self.answering(id.clone(), None, async move |reply| {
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
            reply.send(frame).await;
        });
        None
    }

    /// End of input: stop what runs, let it answer, close every run.
    pub(super) async fn shutdown(&self) {
        // A search still scanning is nobody's now.
        self.searches
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let sessions: Vec<Rc<Session>> = self.sessions.borrow().values().cloned().collect();
        for session in &sessions {
            if session.busy.get() {
                session.cancel().await;
            }
            // Now, not when the rest has ended: the host waits a moment only.
            if let Some(handles) = session.handles() {
                handles.end_mcp();
            }
        }
        // A server started to be tested ends with the connection.
        self.setup.borrow().stop_mcp_test();
        self.sign_ins.borrow().stop();
        let mut tasks = std::mem::take(&mut *self.tasks.borrow_mut());
        while tasks.join_next().await.is_some() {}
        // Read again: a chat that was opening is open now.
        let sessions: Vec<Rc<Session>> = self.sessions.borrow().values().cloned().collect();
        for session in sessions {
            // At the end of input the process is leaving: a refusal changes nothing.
            let _ = session.close().await;
        }
    }
}
