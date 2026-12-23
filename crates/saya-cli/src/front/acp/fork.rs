//! `_saya/forkSession`: a new session holding this one's conversation up to
//! and including a message, in the same folder. The original is not touched:
//! the fork is a record of its own, opened the way `session/load` opens one.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};

use super::messages;
use super::options;
use super::record::Record;
use super::requests::MAX_SESSIONS;
use super::server::Server;
use super::session_open::{self as session, Start};
use super::updates::one_line;
use super::wire::{self, BUSY, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST};

impl Server {
    pub(super) fn fork_session(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let source = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let turns = source.record.borrow().state.turns.len();
        let upto = match params.get("messageId") {
            None | Some(Value::Null) => turns,
            Some(named) => match messages::parse(named, turns) {
                Ok(n) => n,
                Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
            },
        };
        if self.sessions.borrow().len() + self.opening.get() >= MAX_SESSIONS {
            return Some(wire::error(id, INVALID_REQUEST, "too many open sessions"));
        }
        // The record is read while no turn writes it.
        if source.busy.get() {
            return Some(wire::error(
                id,
                BUSY,
                "a prompt is already running on this session",
            ));
        }
        let name = crate::commands::coding::generate_job_id().to_string();
        let record = source.record.borrow().forked(&name, upto);
        self.opening.set(self.opening.get() + 1);
        let offers = self.offers.get();
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let slot = super::opening::OpeningSlot(&server.opening);
            let opened = async {
                Record::write(&server.settings.session_dir, record).await?;
                let peer = Arc::clone(&server.peer);
                let out = server.out.clone();
                session::open(
                    &server.settings,
                    (out, peer),
                    (name, &source.cwd, Start::Load),
                    (offers, None),
                )
                .await
            }
            .await;
            drop(slot);
            let frame = match opened {
                Ok(forked) => {
                    let forked = Rc::new(forked);
                    forked.prepare_live();
                    let mut result = json!({
                        "sessionId": forked.id,
                        "configOptions": options::config_options(&forked),
                    });
                    forked.state_access(&mut result);
                    let skills = std::sync::Arc::clone(&forked.record.borrow().state.skills);
                    let commands = super::content::available_commands(&forked.commands, &skills);
                    let chunks = forked.chunks().clone();
                    server
                        .sessions
                        .borrow_mut()
                        .insert(forked.id.clone(), forked);
                    reply.send(wire::response(&id, result)).await;
                    chunks.send(commands).await;
                    return;
                }
                Err(message) => wire::error(&id, INTERNAL_ERROR, &one_line(&message)),
            };
            reply.send(frame).await;
        });
        None
    }
}
