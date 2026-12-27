//! Opening a session: `session/new` claims a new record, `session/load` takes a
//! saved one and replays what it said. Composing a run is slow, so both answer
//! from a task beside the read loop.

use std::cell::Cell;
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

/// One session being composed, counted until the composing ends, however it
/// ends.
pub(super) struct OpeningSlot<'a>(pub(super) &'a Cell<usize>);

impl Drop for OpeningSlot<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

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
        self.answering(id.clone(), None, async move |reply| {
            if let Some(child) = server.child_record(&name).await {
                server.open_child(&id, &name, child).await;
            } else if let Some(frame) = server.admit(&id, cwd, name, Start::Load, host) {
                reply.send(frame).await;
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
        self.answering(id.clone(), None, async move |reply| {
            let peer = Arc::clone(&server.peer);
            let out = server.out.clone();
            let opened = {
                let _slot = OpeningSlot(&server.opening);
                session::open(
                    &server.settings,
                    (out, peer),
                    (name, &cwd, start),
                    (offers, host),
                )
                .await
            };
            match opened {
                Ok(session) => server.opened(&id, session, start).await,
                Err(message) => {
                    let frame = wire::error(&id, INTERNAL_ERROR, &one_line(&message));
                    reply.send(frame).await;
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
                let message = first + index + 1;
                for (tag, text) in [
                    ("user_message_chunk", &turn.user),
                    ("agent_message_chunk", &turn.assistant),
                ] {
                    // The turn's steps sit between what was asked and said.
                    if tag == "agent_message_chunk" {
                        for update in super::kept_steps::replayed(&turn, message) {
                            chunks.send(update).await;
                        }
                    }
                    // A stopped turn may hold no words of the agent's.
                    if text.is_empty() && turn.ended.is_some() {
                        continue;
                    }
                    let mut meta = super::messages::meta(message);
                    if let Some(kind) = kind_of_turn(text).filter(|_| tag == "user_message_chunk") {
                        meta["saya"]["kind"] = json!(kind);
                    }
                    let mut text = text.clone();
                    if tag == "user_message_chunk" {
                        let (typed, documents) = crate::chat::document_attach::apart(&text);
                        if !documents.is_empty() {
                            meta["saya"]["documents"] = super::documents::replayed(&documents);
                        }
                        text = typed;
                    }
                    let update = json!({
                        "sessionUpdate": tag,
                        "content": {"type": "text", "text": text},
                        "_meta": meta,
                    });
                    chunks.send(update).await;
                }
                if let Some(ended) = &turn.ended {
                    let mut meta = super::messages::meta(message);
                    // A pause reads as it did when it happened.
                    let paused = (ended.how == saya_store::TurnEndKind::Paused).then(|| {
                        let guard = ended.guard.as_deref().unwrap_or_default();
                        let limit = crate::commands::coding::PausedAt::of_ending(ended);
                        super::client_words::paused_at(guard, limit.as_ref())
                    });
                    if let Some((_, why)) = &paused {
                        meta["saya"]["stopped"] = why.clone();
                    }
                    meta["saya"]["ended"] = json!({
                        "how": ended.how,
                        "reason": paused.map_or_else(
                            || super::client_words::without_commands(&ended.reason),
                            |(sentence, _)| sentence,
                        ),
                        "files": ended.files,
                        "moreFiles": ended.more_files,
                    });
                    let update = json!({"sessionUpdate": "session_info_update", "_meta": meta});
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
        session.state_access(&mut result);
        let skills = std::sync::Arc::clone(&session.record.borrow().state.skills);
        let commands = content::available_commands(&session.commands, &skills);
        self.sessions
            .borrow_mut()
            .insert(session.id.clone(), session);
        self.out.send(wire::response(id, result)).await;
        chunks.send(commands).await;
    }
}

/// What a recorded prompt is when the person did not type it, for a client to
/// word it itself.
fn kind_of_turn(prompt: &str) -> Option<&'static str> {
    if prompt.starts_with(crate::slash::review::PROMPT) {
        return Some("review");
    }
    (prompt == crate::chat::plan_handoff::APPROVED).then_some("planApproved")
}
