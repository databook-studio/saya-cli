//! The session's record: claimed the way every surface claims one (the
//! tombstone gate, the state directory, the single-writer lock), written after
//! each answered turn, and read back by `session/load` or by `saya --resume`.

use std::path::Path;
use std::sync::Arc;

use saya_harness::session_lifecycle::{SessionLock, acquire_session_lock, ensure_not_deleted};
use saya_store::{
    FsSessionStore, RedactedSession, RedactedStep, RedactedTurn, RunLink, SessionStore, TurnEnding,
};

use crate::chat::SessionFacts;
use crate::config::runtime::RuntimeConfig;
use crate::interactive::session::lifecycle::paths::create_state_dir;
use crate::interactive::session::lifecycle::resume::{SessionDefaults, state_from_redacted};
use crate::interactive::session::state::SessionState;

/// The most turns a `session/load` replays, and the bytes of each side.
const MAX_REPLAY_TURNS: usize = 20;
const MAX_REPLAY_BYTES: usize = 8 * 1024;

pub(super) struct Record {
    store: FsSessionStore,
    pub(super) state: SessionState,
    /// What a compaction states, applied to the state after each turn.
    pub(super) facts: Arc<SessionFacts>,
    /// The single-writer lock; `None` once the session was closed.
    lock: Option<SessionLock>,
    /// A record of this session is on disk: a change to the session's state
    /// outside a turn (`/clear`, `/model`) is written only then, so a session
    /// that never answered leaves nothing behind.
    saved: bool,
}

fn claim(root: &Path, id: &str) -> Result<(FsSessionStore, SessionLock), String> {
    let store = FsSessionStore::new(root);
    ensure_not_deleted(&store, id).map_err(|error| match error {
        saya_harness::HarnessError::SessionDeleted { .. } => {
            format!("session {id} was deleted; it cannot be opened")
        }
        other => format!("could not check the session state: {other}"),
    })?;
    let state_dir = create_state_dir(root, id)?;
    let lock = acquire_session_lock(&store, &state_dir, id).map_err(|error| match error {
        saya_harness::HarnessError::LockHeld { pid } => format!(
            "session {id} is already running (pid {pid}): a session's state is single-writer"
        ),
        other => format!("could not claim the session lock: {other}"),
    })?;
    Ok((store, lock))
}

impl Record {
    /// Claims a new session `id` over `folder`. An id a record already holds is
    /// refused.
    pub(super) async fn fresh(
        root: &Path,
        id: &str,
        runtime: &RuntimeConfig,
        folder: &Path,
    ) -> Result<Self, String> {
        let (store, lock) = claim(root, id)?;
        if store.load(id).await.map_err(|e| e.to_string())?.is_some() {
            return Err(format!("session {id} already exists: load it instead"));
        }
        let ai = &runtime.resolved.ai;
        let mut state = SessionState::new(id, None, ai.model.clone());
        state.provider = ai.provider.as_str().into();
        state.provider_preset = ai.preset.map(str::to_owned);
        state.allow_data_sharing = ai.allow_data_sharing;
        state.approval_mode = "ask".to_owned();
        state.bind_runtime_endpoint(ai.base_url.as_deref());
        state.workspace_root = Some(folder.display().to_string());
        Ok(Self::of(store, state, lock, false))
    }

    /// Claims the saved session `id`, or says why it cannot be continued.
    pub(super) async fn existing(
        root: &Path,
        id: &str,
        runtime: &RuntimeConfig,
    ) -> Result<Self, String> {
        let (store, lock) = claim(root, id)?;
        let record = store
            .load(id)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("session {id} was not found"))?;
        let ai = &runtime.resolved.ai;
        let defaults = SessionDefaults {
            provider: ai.provider.as_str().into(),
            model: ai.model.clone(),
            allow_data_sharing: ai.allow_data_sharing,
            approval_mode: "ask".into(),
        };
        let mut state = state_from_redacted(record, &defaults);
        // A peer never resumes into an unsandboxed mode, whatever was recorded.
        if state.approval_mode == "bypass" {
            state.approval_mode = "ask".to_owned();
        }
        Ok(Self::of(store, state, lock, true))
    }

    fn of(store: FsSessionStore, state: SessionState, lock: SessionLock, saved: bool) -> Self {
        let facts = SessionFacts::of(&state, None);
        Self {
            store,
            state,
            facts,
            lock: Some(lock),
            saved,
        }
    }

    /// The record of a fork: this session's, under `id`, holding its first
    /// `turns` turns. It owns no run and no summary of older turns (those no
    /// longer describe the shorter conversation).
    pub(super) fn forked(&self, id: &str, turns: usize) -> RedactedSession {
        let mut record = self.state.redacted();
        record.id = id.to_owned();
        record.turns.truncate(turns);
        if turns == 0 {
            record.title = None;
        }
        record.run = None;
        record.continuation = None;
        record.parent = None;
        record
    }

    /// The run the saved record names, as of the last turn it saved.
    pub(super) fn run(&self) -> Option<saya_store::RunLink> {
        self.state.redacted().run
    }

    /// Writes a record of another session: a fork, before it is opened.
    pub(super) async fn write(root: &Path, record: RedactedSession) -> Result<(), String> {
        FsSessionStore::new(root)
            .save(record)
            .await
            .map_err(|error| error.to_string())
    }

    /// Gives the single-writer lock up.
    pub(super) fn release(&mut self) {
        self.lock = None;
    }

    /// The record the run is opened for: the session's own, with its
    /// compaction summary restored (the save drops it) and no run link.
    ///
    /// A loaded session always gets a run of its own, seeded with the record's
    /// conversation: the job it ran on in an earlier process kept its history
    /// in that process, so attaching to it would resume without it. The first
    /// answered turn writes the new run's link.
    pub(super) fn opening(&self) -> RedactedSession {
        let mut record = self.state.redacted();
        record.compaction_summary = self.state.compaction_summary.clone();
        record.run = None;
        record
    }

    /// The turns a load replays, newest last, each side bounded.
    pub(super) fn replay(&self) -> Vec<RedactedTurn> {
        let turns = &self.state.turns;
        let from = turns.len().saturating_sub(MAX_REPLAY_TURNS);
        turns[from..]
            .iter()
            .map(|turn| RedactedTurn {
                user: bound(&turn.user),
                assistant: bound(&turn.assistant),
                ..turn.clone()
            })
            .collect()
    }

    /// Records one turn (with how it ended, when it did not answer, and its
    /// steps) and the run it ran on, then applies the compaction its boundary stated. The write is returned, not awaited: the
    /// record stays readable while it runs. A refused save is the caller's to
    /// report.
    pub(super) fn settle(
        &mut self,
        prompt: &str,
        answer: &str,
        (ended, data_derived): (Option<TurnEnding>, bool),
        (steps, dropped): (Vec<RedactedStep>, u32),
        link: Option<RunLink>,
    ) -> Save {
        match ended {
            Some(ended) => {
                self.state
                    .record_unfinished(prompt, answer, ended, data_derived);
            }
            None => self
                .state
                .record_turn(prompt, answer, data_derived, Vec::new()),
        }
        if let Some(turn) = self.state.turns.last_mut() {
            turn.steps = steps;
            turn.steps_dropped = dropped;
        }
        self.facts.apply(&mut self.state, &|_| None);
        if link.is_some() {
            self.state.run.clone_from(&link);
        }
        self.save_of(link)
    }

    /// The write that keeps the session on disk even though no turn answered: a
    /// session that ran a built-in command is listed, with its folder and time.
    pub(super) fn keep(&mut self, link: Option<RunLink>) -> Option<Save> {
        self.saved = true;
        self.persist(link)
    }

    /// The write of the state a command changed outside a turn, when a record
    /// of the session exists to be kept current. The compaction it may have
    /// stated is applied first.
    pub(super) fn persist(&mut self, link: Option<RunLink>) -> Option<Save> {
        self.facts.apply(&mut self.state, &|_| None);
        self.saved.then(|| self.save_of(link))
    }

    /// A turn's write succeeded: the session is on disk from now on.
    pub(super) fn mark_saved(&mut self) {
        self.saved = true;
    }

    fn save_of(&self, link: Option<RunLink>) -> Save {
        let mut record = self.state.redacted();
        record.run = link;
        Save {
            store: self.store.clone(),
            record,
        }
    }
}

/// One write of a session record, taken from the record and awaited apart.
pub(super) struct Save {
    store: FsSessionStore,
    record: RedactedSession,
}

impl Save {
    pub(super) async fn write(self) -> Result<(), String> {
        self.store
            .save(self.record)
            .await
            .map_err(|error| error.to_string())
    }
}

fn bound(text: &str) -> String {
    let mut end = text.len().min(MAX_REPLAY_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}
