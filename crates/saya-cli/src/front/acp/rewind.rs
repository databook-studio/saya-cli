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
//! A run keeps checkpoints of its own turns only: a message from before the
//! run began (the session was loaded, or its run rolled over) has no
//! checkpoint to restore, and the files scope says so.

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
use crate::chat::Checkpoints;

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
    files: Vec<String>,
    skipped: Vec<String>,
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
        let upto = match messages::parse(named, turns) {
            Ok(n) => n,
            Err(message) => return invalid(&message),
        };
        session.busy.set(true);
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let done = server.rewound(&session, upto, scope, dry).await;
            session.busy.set(false);
            let frame = match done {
                Ok(done) => wire::response(
                    &id,
                    json!({
                        "dryRun": dry,
                        "turnsRemoved": done.turns_removed,
                        "files": done.files,
                        "skipped": done.skipped,
                    }),
                ),
                Err(message) => wire::error(&id, INTERNAL_ERROR, &one_line(&message)),
            };
            server.out.send(frame).await;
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
            files: Vec::new(),
            skipped: Vec::new(),
        };
        if scope.files() {
            (done.files, done.skipped) = files(session, upto, dry).await?;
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
        let record = old.record.borrow().forked(&old.id, upto);
        let (mode, effort) = (
            old.mode_id(),
            old.record.borrow().state.reasoning_effort,
        );
        Record::write(&self.settings.session_dir, record).await?;
        old.close().await?;
        let reopened = session::open(
            &self.settings,
            (self.out.clone(), Arc::clone(&self.peer)),
            (old.id.clone(), &old.cwd, Start::Load),
            (self.offers.get(), None),
        )
        .await?;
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
/// run) the files a later turn edited. The paths changed, and the paths left
/// as they stand because another run changed them since.
async fn files(
    session: &Session,
    upto: usize,
    dry: bool,
) -> Result<(Vec<String>, Vec<String>), String> {
    let Some(checkpoints) = session.line.borrow().checkpoints() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let all = checkpoints.checkpoints().await?;
    if all.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let base = session.run_base.get().0;
    let target = upto
        .checked_sub(base)
        .and_then(|turn| u32::try_from(turn).ok())
        .and_then(|turn| all.iter().map(|c| c.turn).filter(|t| *t <= turn).max())
        .ok_or_else(|| {
            "that message came before this session's current run, which holds no checkpoint \
             of it: its files cannot be restored"
                .to_owned()
        })?;
    if dry {
        return Ok((checkpoints.edited_after(target)?, Vec::new()));
    }
    let restored = checkpoints.restore(target).await?;
    Ok((restored.restored, restored.changed_elsewhere))
}
