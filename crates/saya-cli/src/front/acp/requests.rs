//! The requests the server answers: what each method checks, and the tasks
//! that answer the slow ones (opening a session, running a prompt) beside the
//! read loop, which must stay free to read the next frame.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};

use super::content;
use super::modes;
use super::schema;
use super::server::Server;
use super::session::{self, Session};
use super::updates::one_line;
use super::wire::{self, BUSY, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND};

/// Open sessions per process.
const MAX_SESSIONS: usize = 4;
/// The most prompt text one request may carry.
const MAX_PROMPT_BYTES: usize = 256 * 1024;

impl Server {
    /// The answer to one request, or `None` when a task answers it later.
    /// A notification: `session/cancel` stops the turn in flight, and anything
    /// else (or a cancel with nothing running) is ignored without an answer.
    pub(super) fn notification(self: &Rc<Self>, method: &str, params: &Value) {
        if method != "session/cancel" {
            return;
        }
        let Some(name) = params.get("sessionId").and_then(Value::as_str) else {
            return;
        };
        let Some(session) = self.sessions.borrow().get(name).cloned() else {
            return;
        };
        if session.busy.get() {
            self.tasks
                .borrow_mut()
                .spawn_local(async move { session.cancel().await });
        }
    }

    pub(super) fn request(
        self: &Rc<Self>,
        id: &Value,
        method: &str,
        params: Value,
    ) -> Option<String> {
        let answered = match method {
            "initialize" => match schema::offered_version(&params) {
                Ok(_) => Ok(wire::response(id, schema::initialize_result())),
                Err(message) => Err((INVALID_PARAMS, message.to_owned())),
            },
            "session/new" => return self.new_session(id, &params),
            "session/prompt" => return self.prompt(id, &params),
            "session/set_mode" => return self.set_mode(id, &params),
            _ => Err((METHOD_NOT_FOUND, "method not found".to_owned())),
        };
        Some(answered.unwrap_or_else(|(code, message)| wire::error(id, code, &message)))
    }

    fn new_session(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let cwd = match schema::session_folder(params) {
            Ok(cwd) => cwd,
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        };
        if self.sessions.borrow().len() + self.opening.get() >= MAX_SESSIONS {
            return Some(wire::error(id, INVALID_REQUEST, "too many open sessions"));
        }
        self.opening.set(self.opening.get() + 1);
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let session_id = crate::commands::coding::generate_job_id().to_string();
            let peer = Arc::clone(&server.peer);
            let out = server.out.clone();
            let opened = session::open(&server.settings, out, peer, session_id, &cwd).await;
            server.opening.set(server.opening.get() - 1);
            let frame = match opened {
                Ok(session) => {
                    let reply = wire::response(
                        &id,
                        json!({ "sessionId": session.id, "modes": modes::state(session.mode_id()) }),
                    );
                    let commands = content::available_commands(&session.commands);
                    let chunks = session.chunks().clone();
                    server
                        .sessions
                        .borrow_mut()
                        .insert(session.id.clone(), Rc::new(session));
                    server.out.send(reply).await;
                    chunks.send(commands).await;
                    return;
                }
                Err(message) => wire::error(&id, INTERNAL_ERROR, &one_line(&message)),
            };
            server.out.send(frame).await;
        });
        None
    }

    fn set_mode(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let Some(name) = params.get("sessionId").and_then(Value::as_str) else {
            return invalid("sessionId is required");
        };
        let Some(session) = self.sessions.borrow().get(name).cloned() else {
            return invalid("unknown session");
        };
        let Some(mode) = params.get("modeId").and_then(Value::as_str) else {
            return invalid("modeId is required");
        };
        let current = match session.set_mode(mode) {
            Ok(current) => current,
            Err(message) => return invalid(&message),
        };
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            server.out.send(wire::response(&id, json!({}))).await;
            let update = json!({"sessionUpdate": "current_mode_update", "currentModeId": current});
            session.chunks().send(update).await;
        });
        None
    }

    fn prompt(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let Some(name) = params.get("sessionId").and_then(Value::as_str) else {
            return invalid("sessionId is required");
        };
        let Some(session) = self.sessions.borrow().get(name).cloned() else {
            return invalid("unknown session");
        };
        let prompt = match content::parse(params, &session.cwd, &session.commands, MAX_PROMPT_BYTES)
        {
            Ok(prompt) => prompt,
            Err(message) => return invalid(&message),
        };
        if session.busy.replace(true) {
            return Some(wire::error(
                id,
                BUSY,
                "a prompt is already running on this session",
            ));
        }
        let text = match session.compose(prompt) {
            Ok(text) => text,
            Err(message) => {
                session.busy.set(false);
                return invalid(&one_line(&message));
            }
        };
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let result = session.prompt(text).await;
            session.busy.set(false);
            let frame = match result {
                Ok(reason) => wire::response(&id, json!({ "stopReason": reason })),
                Err(message) => wire::error(&id, INTERNAL_ERROR, &message),
            };
            server.out.send(frame).await;
        });
        None
    }

    /// End of input: stop what runs, let it answer, close every run.
    pub(super) async fn shutdown(&self) {
        let sessions: Vec<Rc<Session>> = self.sessions.borrow().values().cloned().collect();
        for session in &sessions {
            if session.busy.get() {
                session.cancel().await;
            }
        }
        let mut tasks = std::mem::take(&mut *self.tasks.borrow_mut());
        while tasks.join_next().await.is_some() {}
        for session in sessions {
            session.close().await;
        }
    }
}
