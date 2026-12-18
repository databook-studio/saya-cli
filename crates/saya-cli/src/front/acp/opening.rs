//! Opening a session: `session/new` claims a new record, `session/load` takes a
//! saved one and replays what it said. Composing a run is slow, so both answer
//! from a task beside the read loop.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};

use super::content;
use super::db::{self, HostConnections};
use super::modes;
use super::options;
use super::requests::MAX_SESSIONS;
use super::schema;
use super::server::Server;
use super::session::Session;
use super::session_open::{self as session, Start};
use super::updates::one_line;
use super::wire::{self, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST};

impl Server {
    pub(super) fn new_session(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let cwd = match schema::session_folder(params) {
            Ok(cwd) => cwd,
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        };
        let host = match db::parse(params) {
            Ok(host) => host,
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        };
        let name = crate::commands::coding::generate_job_id().to_string();
        self.admit(id, cwd, name, Start::Fresh, host)
    }

    pub(super) fn load_session(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let cwd = match schema::session_folder(params) {
            Ok(cwd) => cwd,
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        };
        let Some(name) = params.get("sessionId").and_then(Value::as_str) else {
            return Some(wire::error(id, INVALID_PARAMS, "sessionId is required"));
        };
        if self.sessions.borrow().contains_key(name) {
            return Some(wire::error(
                id,
                INVALID_PARAMS,
                "that session is already open",
            ));
        }
        let host = match db::parse(params) {
            Ok(host) => host,
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        };
        // A child session is read from its record; anything else opens a run.
        let (server, id, name) = (Rc::clone(self), id.clone(), name.to_owned());
        self.tasks.borrow_mut().spawn_local(async move {
            if let Some(child) = server.child_record(&name).await {
                server.open_child(&id, &name, child).await;
            } else if let Some(frame) = server.admit(&id, cwd, name, Start::Load, host) {
                server.out.send(frame).await;
            }
        });
        None
    }

    fn admit(
        self: &Rc<Self>,
        id: &Value,
        cwd: PathBuf,
        name: String,
        start: Start,
        host: Option<HostConnections>,
    ) -> Option<String> {
        if self.sessions.borrow().len() + self.opening.get() >= MAX_SESSIONS {
            return Some(wire::error(id, INVALID_REQUEST, "too many open sessions"));
        }
        self.opening.set(self.opening.get() + 1);
        let offers = self.offers.get();
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let peer = Arc::clone(&server.peer);
            let out = server.out.clone();
            let opened = session::open(
                &server.settings,
                (out, peer),
                (name, &cwd, start),
                (offers, host),
            )
            .await;
            server.opening.set(server.opening.get() - 1);
            match opened {
                Ok(session) => server.opened(&id, session, start).await,
                Err(message) => {
                    let frame = wire::error(&id, INTERNAL_ERROR, &one_line(&message));
                    server.out.send(frame).await;
                }
            }
        });
        None
    }

    /// The session is open: a load replays its turns first, then every opening
    /// answers with the modes and announces the user's commands.
    pub(super) async fn opened(&self, id: &Value, session: Session, start: Start) {
        let session = Rc::new(session);
        session.prepare_live();
        let chunks = session.chunks().clone();
        if start == Start::Load {
            let replayed = session.replay();
            let first = session.record.borrow().state.turns.len() - replayed.len();
            for (index, turn) in replayed.into_iter().enumerate() {
                for (tag, text) in [
                    ("user_message_chunk", &turn.user),
                    ("agent_message_chunk", &turn.assistant),
                ] {
                    let update = json!({
                        "sessionUpdate": tag,
                        "content": {"type": "text", "text": text},
                        "_meta": super::messages::meta(first + index + 1),
                    });
                    chunks.send(update).await;
                }
            }
        }
        let mut result = match start {
            Start::Fresh => {
                json!({
                    "sessionId": session.id,
                    "modes": modes::state(session.mode_id(), session.allow_bypass),
                    "configOptions": options::config_options(&session),
                })
            }
            Start::Load => json!({
                "modes": modes::state(session.mode_id(), session.allow_bypass),
                "configOptions": options::config_options(&session),
            }),
        };
        if let Some(connections) = &session.connections {
            result["_meta"] = json!({"saya": {"connections": connections}});
        }
        let commands = content::available_commands(&session.commands);
        self.sessions
            .borrow_mut()
            .insert(session.id.clone(), session);
        self.out.send(wire::response(id, result)).await;
        chunks.send(commands).await;
    }
}
