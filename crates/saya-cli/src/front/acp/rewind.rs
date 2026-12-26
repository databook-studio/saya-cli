//! `_saya/rewind {sessionId, messageId, scope, dryRun}`: the session put back
//! to the end of a message.
//!
//! `conversation` drops the turns after the message and reopens the session's
//! run on what is left (the way `session/load` opens one). `files` restores the
//! files through the run's own checkpoints, the one rewind `/rewind` performs.
//! `both` does the files first and cuts the conversation only if they went
//! back. A dry run states what would change and changes nothing. Refused while
//! a prompt runs.
//!
//! Files go back to what stood at the end of the message, `msg-0` naming the
//! state before the first one. A message the run's checkpoints cannot speak
//! for is refused in words.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};

use super::messages;
use super::record::Record;
use super::server::Server;
use super::session::Session;
use super::session_open::{self as session, Start};
use super::updates::one_line;
use super::wire::{self, BUSY, INTERNAL_ERROR, INVALID_PARAMS};
use crate::commands::coding::ToMessage;

#[derive(Clone, Copy)]
enum Scope {
    Conversation,
    Files,
    Both,
}

impl Scope {
    fn parse(value: Option<&Value>) -> Option<Self> {
        match value?.as_str()? {
            "conversation" => Some(Self::Conversation),
            "files" => Some(Self::Files),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    fn files(self) -> bool {
        matches!(self, Self::Files | Self::Both)
    }

    fn conversation(self) -> bool {
        matches!(self, Self::Conversation | Self::Both)
    }
}

/// What a rewind changed, or would change.
struct Outcome {
    turns_removed: usize,
    files: ToMessage,
}

impl Server {
    pub(super) fn rewind(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let Some(scope) = Scope::parse(params.get("scope")) else {
            return invalid("scope is conversation, files or both");
        };
        let dry = match params.get("dryRun") {
            None => false,
            Some(Value::Bool(dry)) => *dry,
            Some(_) => return invalid("dryRun must be a boolean"),
        };
        let Some(named) = params.get("messageId") else {
            return invalid("messageId is required");
        };
        if session.busy.get() {
            return Some(wire::error(
                id,
                BUSY,
                "a prompt is already running on this session",
            ));
        }
        let turns = session.record.borrow().state.turns.len();
        let upto = match messages::parse_point(named, turns) {
            Ok(n) => n,
            Err(message) => return invalid(&message),
        };
        session.busy.set(true);
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), Some(Rc::clone(&session)), async move |reply| {
            let done = server.rewound(&session, upto, scope, dry).await;
            session.busy.set(false);
            let frame = match done {
                Ok(done) => wire::response(
                    &id,
                    json!({
                        "dryRun": dry,
                        "turnsRemoved": done.turns_removed,
                        "files": done.files.files,
                        "skipped": done.files.skipped,
                        "commandsRan": done.files.commands_ran,
                    }),
                ),
                Err(message) => wire::error(&id, INTERNAL_ERROR, &one_line(&message)),
            };
            reply.send(frame).await;
        });
        None
    }

    async fn rewound(
        self: &Rc<Self>,
        session: &Rc<Session>,
        upto: usize,
        scope: Scope,
        dry: bool,
    ) -> Result<Outcome, String> {
        let mut done = Outcome {
            turns_removed: 0,
            files: ToMessage::default(),
        };
        if scope.files() {
            done.files = files(session, upto, dry).await?;
        }
        if scope.conversation() {
            done.turns_removed = session.record.borrow().state.turns.len() - upto;
            if !dry && done.turns_removed > 0 {
                self.cut(session, upto).await?;
            }
        }
        Ok(done)
    }

    /// Drops the turns after `upto` from the record and reopens the session on
    /// it, under the same id, keeping the mode and the effort in force.
    async fn cut(self: &Rc<Self>, old: &Rc<Session>, upto: usize) -> Result<(), String> {
        let mut record = old.record.borrow().forked(&old.id, upto);
        // The same session goes on, so it keeps naming the run that ran it.
        record.run = old.record.borrow().run();
        let (mode, effort) = (old.mode_id(), old.record.borrow().state.reasoning_effort);
        Record::write(&self.settings.session_dir, record).await?;
        old.close().await?;
        let reopened = session::open(
            &self.settings,
            (self.out.clone(), Arc::clone(&self.peer)),
            (old.id.clone(), &old.cwd, Start::Load),
            (self.offers.get(), None),
        )
        .await?;
        reopened.told.replace(old.told.take());
        // The chat goes on: what it held at that message it holds still.
        let held = old.line.borrow().documents();
        (reopened.line.borrow().documents()).go_on_from(&held, upto);
        reopened.announce_access().await;
        reopened.set_mode(mode)?;
        if let Some(effort) = effort {
            reopened.set_effort(effort.as_str()).await?;
        }
        self.sessions
            .borrow_mut()
            .insert(old.id.clone(), Rc::new(reopened));
        Ok(())
    }
}

/// The files of the message: put back through the run's checkpoints, or (a dry
/// run) what that would do.
async fn files(session: &Session, upto: usize, dry: bool) -> Result<ToMessage, String> {
    let Some(job) = session.line.borrow().run_job() else {
        return Ok(ToMessage::default());
    };
    let upto = u32::try_from(upto).map_err(|_| "messageId is out of range".to_owned())?;
    let previous = session.record.borrow().run().map(|run| run.job.to_string());
    job.rewind_to_message(upto, previous.as_deref(), dry).await
}
