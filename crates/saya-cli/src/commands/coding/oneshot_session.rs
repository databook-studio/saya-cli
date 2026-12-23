//! The session a `saya -p` run belongs to.
//!
//! A headless run is a session of one turn: it claims its id the way an
//! interactive session does (the tombstone gate, the state directory, the
//! single-writer lock), may continue a saved one by id, and leaves a record the
//! interactive surfaces resume. What the record means for the run it names —
//! attach it, prepare its next epoch, start a run of its own, or refuse — is
//! the one decision the interactive front reads ([`resume_opening`]).
//!
//! The record states only what the run did: its settled turns and the link to
//! its job. An edit-capable consent is not carried over: a resumed session asks.

use super::{CodingApplication, CodingAuthorization, CodingError, NativeCodingJob, OneShotMode};
use crate::chat::after_prepare;
use crate::config::runtime::RuntimeConfig;
use crate::interactive::session::lifecycle::paths::{create_state_dir, default_session_dir};
use crate::interactive::session::lifecycle::resume::{SessionDefaults, state_from_redacted};
use crate::interactive::session::line_chat::{ResumeOpening, record_facts, resume_opening};
use crate::interactive::session::state::SessionState;
use saya_agent::{AgentOutput, CancellationToken};
use saya_harness::session_lifecycle::{SessionLock, acquire_session_lock, ensure_not_deleted};
use saya_store::{FsSessionStore, RedactedSession, SessionStore, SqliteStateStore, StoreError};
use saya_types::JobId;
use std::{path::Path, sync::Arc};

/// A claimed session: its id, the record the run continues (if any), and the
/// lock that makes this process its one writer until the value is dropped.
pub(super) struct HeadlessSession {
    store: FsSessionStore,
    state: SessionState,
    /// What the run continues: the record as saved, when the run resumed one.
    prior: Option<RedactedSession>,
    _lock: SessionLock,
}

/// What the run is: the job to drive, the conversation it begins with, and the
/// message of its turn.
pub(super) struct Opened {
    pub(super) job: Arc<NativeCodingJob>,
    pub(super) seed: Vec<crate::chat::SettledTurn>,
}

impl HeadlessSession {
    /// Claims a fresh session named `id`. An id a record already holds is
    /// refused: continuing it is `--resume`'s.
    pub(super) async fn fresh(
        id: &str,
        runtime: &RuntimeConfig,
        mode: OneShotMode,
        folder: &Path,
    ) -> Result<Self, String> {
        let (store, lock) = claim(id)?;
        if store
            .load(id)
            .await
            .map_err(|error| error.to_string())?
            .is_some()
        {
            return Err(format!(
                "session {id} already exists: continue it with `--resume {id}`, or choose another id"
            ));
        }
        let ai = &runtime.resolved.ai;
        let mut state = SessionState::new(id, None, ai.model.clone());
        state.provider = ai.provider.as_str().into();
        state.provider_preset = ai.preset.map(str::to_owned);
        state.allow_data_sharing = ai.allow_data_sharing;
        state.approval_mode = recorded_mode(mode).to_owned();
        state.bind_runtime_endpoint(ai.base_url.as_deref());
        state.workspace_root = Some(folder.display().to_string());
        Ok(Self {
            store,
            state,
            prior: None,
            _lock: lock,
        })
    }

    /// Claims the saved session `id`, or says why it cannot be continued.
    pub(super) async fn resume(id: &str, runtime: &RuntimeConfig) -> Result<Self, String> {
        let (store, lock) = claim(id)?;
        let record = store
            .load(id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("requested session {id} was not found"))?;
        let ai = &runtime.resolved.ai;
        let defaults = SessionDefaults {
            provider: ai.provider.as_str().into(),
            model: ai.model.clone(),
            allow_data_sharing: ai.allow_data_sharing,
            approval_mode: "read-only".into(),
        };
        Ok(Self {
            state: state_from_redacted(record.clone(), &defaults),
            store,
            prior: Some(record),
            _lock: lock,
        })
    }

    /// The session's name, which is what the result states as `session_id`.
    pub(super) fn id(&self) -> &str {
        &self.state.id
    }

    /// The job the run drives and what it begins with. A fresh session drives
    /// the job its caller created (`create`); a resumed one follows its record's
    /// link — the linked job's next epoch, or a job of its own when the link
    /// cannot be taken.
    pub(super) async fn open(
        &self,
        application: &Arc<CodingApplication>,
        state_root: &Path,
        create: impl AsyncFnOnce() -> Result<Arc<NativeCodingJob>, CodingError>,
    ) -> Result<Opened, Box<dyn std::error::Error>> {
        let Some(record) = self.prior.as_ref() else {
            return Ok(Opened {
                job: create().await?,
                seed: Vec::new(),
            });
        };
        let facts = record_facts(
            state_root,
            record,
            &SqliteStateStore::new(crate::state_path::state_db_path()),
        )
        .await;
        let kept = self.state.replayed_pairs();
        match resume_opening(record, facts) {
            ResumeOpening::Refused { sentence } => Err(sentence.into()),
            // A run of an earlier process kept its history in that process,
            // so attaching to it carries the record's conversation too.
            ResumeOpening::Attach { job } => Ok(Opened {
                job: resume_job(application, &job).await?,
                seed: kept,
            }),
            ResumeOpening::NewEpoch { job, .. } => Ok(Opened {
                job: resume_job(application, &job).await?,
                seed: kept,
            }),
            ResumeOpening::ReadOnly { .. } => Ok(Opened {
                job: create().await?,
                seed: kept,
            }),
        }
    }

    /// Records the run: the turn it ran, with how it ended when it did not
    /// answer, and the link to the job and epoch it ran at. A refused save is the caller's to report.
    pub(super) async fn settle(
        mut self,
        job: &NativeCodingJob,
        task: &str,
        output: Option<&AgentOutput>,
    ) -> Result<(), StoreError> {
        let data_derived = job.turn_data_derived();
        if let Some(unfinished) = job.take_unfinished() {
            let (answer, ending) = (unfinished.answer, unfinished.ending);
            self.state
                .record_unfinished(task, answer, ending, data_derived);
        } else if let Some(output) = output {
            self.state.record_turn(
                task,
                output.answer.clone(),
                data_derived || output.used_bounded_sql_query,
                output.tool_metadata.clone(),
            );
        }
        let mut record = self.state.redacted();
        after_prepare(&mut record, job.job_id(), job.epoch());
        self.store.save(record).await
    }
}

/// The session's claim: its tombstone gate, its state directory and its lock.
fn claim(id: &str) -> Result<(FsSessionStore, SessionLock), String> {
    let root = default_session_dir();
    let store = FsSessionStore::new(&root);
    ensure_not_deleted(&store, id).map_err(|error| match error {
        saya_harness::HarnessError::SessionDeleted { .. } => {
            format!("session {id} was deleted; it cannot be opened")
        }
        other => format!("could not check the session state: {other}"),
    })?;
    let state_dir = create_state_dir(&root, id)?;
    let lock = acquire_session_lock(&store, &state_dir, id).map_err(|error| match error {
        saya_harness::HarnessError::LockHeld { pid } => format!(
            "session {id} is already running (pid {pid}): a session's state is single-writer; \
             stop the other process or start a new session"
        ),
        other => format!("could not claim the session lock: {other}"),
    })?;
    Ok((store, lock))
}

/// The consent a record carries: only the postures that cannot edit. A session
/// resumed from a headless edit run starts asking.
fn recorded_mode(mode: OneShotMode) -> &'static str {
    match mode {
        OneShotMode::ReadOnly => "read-only",
        OneShotMode::Never => "never",
        OneShotMode::AcceptEdits | OneShotMode::Bypass => "ask",
    }
}

/// The engine's own resume of the linked job, under the run's own consent.
async fn resume_job(
    application: &Arc<CodingApplication>,
    job: &JobId,
) -> Result<Arc<NativeCodingJob>, CodingError> {
    let proposal = application.propose_resume(job).await?;
    let consent = CodingAuthorization::scoped(&proposal)?;
    application
        .resume(job, &consent, CancellationToken::new())
        .await
}
