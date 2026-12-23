//! Composing one chat session's run.
//!
//! A session is a job run with a front end: what it hands the run core at open
//! is a job request, the run's per-turn inputs, the run's one mode cell, and the
//! operator every call of the run is put to. [`RunComposition`] builds those
//! from what the session resolved — its databases, the shape of its folder, its
//! mode, its privacy and memory settings — and opens the run with them, so the
//! session above it knows no epoch, no slot, no lease.
//!
//! **Nothing is asked to open a run.** Consent to open is the session's mode:
//! the composition states an approval for exactly the request it just built, so
//! composing and opening are silent — a person is asked about a *call* of the
//! run, never about the run itself.
//!
//! **The mode stays switchable.** The run is composed as an attached launch, so
//! the cell [`RunComposition::mode_cell`] hands out is the same cell the root's
//! `shell` and the database lane read on every call: a mode switched between two
//! calls decides the second.
//!
//! **The mode is the surface.** The run's mode and the front's own answer to
//! "can this surface obtain a per-call approval at all" are stated at
//! composition, so the root's tool advertisement offers exactly what the mode
//! reaches: a session with nobody to ask carries no write-shaped tool.
//!
//! **The database is the plugin's.** With a database resolved the registry holds
//! the database plugin's chat surface, which states the database section of the
//! run's prompt, offers the SQL tools, and — through its lane — decides them;
//! with none the same registry is composed and the plugin simply does not
//! activate, so the run carries zero database bytes.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use saya_agent::{ApprovalPolicy, CancellationToken, NoopEventSink};
use saya_config::MemoryMode;
use saya_types::JobId;

use super::compose_plugins::{self, PluginSetup};
use super::workspace_shape::WorkspaceShape;
use super::{ChatFront, SessionOperator, folder_access};
#[cfg(feature = "databases")]
use crate::agent::tools::CaptureHook;
use crate::agent::tools::consent::Operator;
use crate::agent::tools::shell_policy::ModeCell;
use crate::commands::coding::{
    CodingApplication, CodingAuthorization, CodingError, CodingJobRequest, JobOrigin, Launch,
    NativeCodingJob, RunPlugins, TurnInputs,
};
use crate::connection::ConnectionRegistry;
use crate::plugins::database::DatabaseBudget;

/// A session's run, as the session states it: the facts the composition builds
/// the run's request, inputs, mode cell and operator from.
pub(crate) struct SessionRun {
    /// Shared with the providers composed ahead of the run.
    pub(crate) hold: Arc<crate::data_hold::DataHold>,
    /// The surface the run's questions are put to.
    pub(crate) front: Arc<dyn ChatFront>,
    /// The session's name: the run's job id and the label its request states.
    pub(crate) session: String,
    /// The session's approval mode — the consent to open, and the mode the
    /// run's one cell starts in.
    pub(crate) mode: ApprovalPolicy,
    /// The database budget a turn of this run spends once it uses the database:
    /// the chat's `[limits.database]`, or the one-shot ask's override of it.
    pub(crate) budget: DatabaseBudget,
    /// What a run may do with the folder the session opened over.
    pub(crate) shape: WorkspaceShape,
    /// The databases the session resolved, primary first: the plugin's
    /// connections, and what its prompt section is composed from.
    pub(crate) connections: ConnectionRegistry,
    /// Whether query rows may reach the model.
    pub(crate) allow_query_data: bool,
    /// The session's memory mode, and whether it can honour it.
    pub(crate) memory: MemoryMode,
    pub(crate) memory_reachable: bool,
    /// The session's query-capture hook, when the front previews what it runs.
    #[cfg(feature = "databases")]
    pub(crate) capture: Option<CaptureHook>,
    /// The provider the run's post-turn learning pass calls, for a session whose
    /// memory mode is on. `None` means the run learns nothing: nothing is
    /// extracted after a turn and nothing is announced.
    pub(crate) learning: Option<Arc<dyn saya_agent::ChatProvider>>,
    /// The model that pass asks for when the side role moved it to its own
    /// endpoint; `None` keeps the main route's side model.
    pub(crate) learning_model: Option<String>,
    /// The session's live task list, for a session that states one: the run's
    /// `checklist` writes through it, and its turns render it at the turn's
    /// start instead of the root rendering it mid-turn.
    pub(crate) tasks: Option<crate::interactive::session::tasks::SessionTasks>,
    /// The session facts this run's requests carry — the compaction narrative
    /// and the continuation record — when a session states them.
    pub(crate) facts: Option<Arc<super::SessionFacts>>,
    /// The profile the session was configured on that this run is *not*
    /// attached to, when it could not be opened: the run is a session with no
    /// database, and a surface says so rather than naming a profile it does
    /// not hold (`/connect` opens a new run over one that is there).
    pub(crate) skipped_primary: Option<String>,
    /// The skills this session loaded: the plugin that offers them is part of
    /// the run's registry only when there is at least one.
    pub(crate) skills: Arc<crate::plugins::skills::Skills>,
    /// What the person types, for a session with somebody at it: the run may
    /// then `remember`.
    pub(crate) typed: Option<Arc<crate::plugins::memory::TypedWords>>,
}

/// One session's composed run: the job that runs it, what its one open is given,
/// the operator its calls are put to, and the mode cell every call reads.
pub(crate) struct RunComposition {
    job: Arc<NativeCodingJob>,
    /// What the run is opened with, taken by the one open — so a second open
    /// meets the job's own `Busy` rather than a second turn.
    inputs: Mutex<Option<TurnInputs>>,
    /// The session's operator, as it was attached to the run.
    operator: Arc<SessionOperator>,
    /// The run's one mode cell.
    mode: ModeCell,
    /// The configured profile this run opened without, when it could not be
    /// opened at all.
    skipped_primary: Option<String>,
    /// Why the run may not write its folder, when its shape said so.
    held: Option<&'static str>,
}

impl RunComposition {
    /// Builds the session's run over `application` — the request, the run's
    /// plugin registry, the mode cell and the operator — and creates the job.
    /// Nobody is asked: the approval the job is created under is the one this
    /// composition just stated for its own request.
    pub(crate) async fn compose(
        application: Arc<CodingApplication>,
        run: SessionRun,
    ) -> Result<Self, CodingError> {
        Self::compose_seeded(application, run, Vec::new()).await
    }

    /// The same, seeded with the conversation the run begins with: the settled
    /// (prompt, answer) pairs a session hands the run that follows the one they
    /// were said on, oldest first. The seed is the run's history and never its
    /// `request.task`, which stays the job's stable label.
    pub(crate) async fn compose_seeded(
        application: Arc<CodingApplication>,
        run: SessionRun,
        seed: Vec<crate::chat::SettledTurn>,
    ) -> Result<Self, CodingError> {
        let SessionRun {
            hold,
            front,
            session,
            mode,
            budget,
            shape,
            connections,
            allow_query_data,
            memory,
            memory_reachable,
            #[cfg(feature = "databases")]
            capture,
            learning,
            learning_model,
            tasks,
            facts,
            skipped_primary,
            skills,
            typed,
        } = run;
        // The surface's own fact, stated beside the operator that answers its
        // asks: a front with nobody to ask cannot reach a write-shaped call, so
        // the run advertises none of them (see `saya_agent::mode_advertises`).
        let can_obtain_approval = front.can_obtain_approval();
        let editor = front.editor();
        let asker = super::compose_memory::listening(front.asker(), typed.as_ref());
        let sql_events = front.sql_events();
        let delivers_background = front.delivers_background();
        let notices = Arc::clone(&front);
        let operator = Arc::new(SessionOperator::new(front));
        let application = Launch::Attached(mode).compose(application);
        application.with_approval_surface(can_obtain_approval);
        let application = application.with_operator(Arc::clone(&operator) as Arc<dyn Operator>);
        let mut shape = shape;
        let job = loop {
            // The one `[tools] allow` list narrows this run exactly as it
            // narrows every other surface's: the request states it, so the root
            // advertises only the names the list keeps (minus the database
            // plugin's, which follow their connection).
            let request = request(&session, &shape, application.snapshot_taken(&session))?
                .with_tools_allow(application.stated_tools(&[])?)?;
            // The session's mode is the consent to open: the approval is scoped
            // to the exact request built here, so no question is put to anybody.
            let proposal = application.propose(&request).await?;
            let approval = CodingAuthorization::scoped(&proposal)?;
            let token = CancellationToken::new();
            match application.create(request, &approval, token).await {
                // The folder was taken after its shape was read: the session
                // still opens, reading it.
                Err(CodingError::InPlaceRootBusy) if shape == WorkspaceShape::Writable => {
                    shape = WorkspaceShape::ReadOnlyFiles {
                        reason: "the folder was taken while the run opened".to_owned(),
                    };
                }
                created => break created?,
            }
        };
        hold.tell_front(&notices);
        job.adopt_data_hold(hold);
        let held = matches!(shape, WorkspaceShape::ReadOnlyFiles { .. })
            .then(|| folder_access::held_reason(&application));
        // A front that can deliver later takes the background helpers' notices
        // and, with that, the `background` argument of `helpers`.
        if delivers_background {
            let panel = Arc::clone(&notices);
            job.deliver_background_through(Arc::new(move |message| {
                notices.emit(super::ChatEvent::Notice { message });
            }));
            // The same front lists and stops the helpers the run holds.
            panel.attach_work(Arc::new(super::RunWork::new(Arc::clone(&job))));
        }
        // The session's "always allow" answer saves into the launch project's
        // store; a session whose directory cannot be read offers none.
        if let Ok(cwd) = std::env::current_dir() {
            let resolved = &job.runtime_config().resolved;
            operator.enable_always_allow(crate::always_allow::AlwaysAllow::new(
                crate::always_allow::store_for(&cwd),
                &session,
                &resolved.permissions.rules,
                &resolved.session_deny.programs,
                &crate::always_allow::project_root(&cwd),
            ));
        }
        let remembering = super::compose_memory::remembering(&application, &shape, typed);
        // The session's skills are the ones its helpers may be given.
        job.offer_skills(Arc::clone(&skills));
        let plugins = compose_plugins::run_plugins(
            &application,
            &job,
            PluginSetup {
                connections,
                allow_query_data,
                memory,
                memory_reachable,
                #[cfg(feature = "databases")]
                #[cfg(feature = "databases")]
                capture,
                learning,
                learning_model,
                budget,
                skills,
                editor,
                asker,
                remembering,
                sql_events,
            },
        )
        .await?;
        let mode = job.approval_mode();
        Ok(Self {
            job,
            inputs: Mutex::new(Some(TurnInputs {
                policy: None,
                plugins: Some(plugins),
                seed,
                tasks,
                facts,
            })),
            operator,
            mode,
            skipped_primary,
            held,
        })
    }

    /// The plugins a run the front resumed activates, out of the same registry
    /// a composed run's are composed from: a resumed session keeps the database
    /// plugin it had, on the same connections and under the same budget.
    pub(crate) async fn resumed_plugins(
        application: &CodingApplication,
        job: &NativeCodingJob,
        run: SessionRun,
    ) -> Result<RunPlugins, CodingError> {
        job.offer_skills(Arc::clone(&run.skills));
        compose_plugins::run_plugins(
            application,
            job,
            PluginSetup {
                connections: run.connections,
                allow_query_data: run.allow_query_data,
                memory: run.memory,
                memory_reachable: run.memory_reachable,
                #[cfg(feature = "databases")]
                capture: run.capture,
                learning: run.learning,
                learning_model: run.learning_model,
                budget: run.budget,
                skills: run.skills,
                editor: run.front.editor(),
                asker: super::compose_memory::listening(run.front.asker(), run.typed.as_ref()),
                remembering: super::compose_memory::remembering(application, &run.shape, run.typed),
                sql_events: run.front.sql_events(),
            },
        )
        .await
    }

    /// Opens the run and runs no turn. After it the run holds its provider,
    /// toolset, plugin sections and lease, and the session's first message is
    /// the run's first turn. Nothing is asked: the run was consented to when it
    /// was composed, under the session's mode.
    pub(crate) async fn open(&self) -> Result<(), CodingError> {
        let inputs = self.inputs().take().unwrap_or_default();
        self.job.run_prepare(&NoopEventSink, inputs).await
    }

    /// The run's job: what the session's turns are run on.
    pub(crate) fn job(&self) -> &Arc<NativeCodingJob> {
        &self.job
    }

    /// The run's one mode cell, shared with everything that decides a call: a
    /// mode stated here is the mode the next call resolves.
    pub(crate) fn mode_cell(&self) -> ModeCell {
        self.mode.clone()
    }

    /// The session's operator: the one attached to the run, and the one whose
    /// "yes for this run" store every lane of the run records into.
    pub(crate) fn operator(&self) -> &Arc<SessionOperator> {
        &self.operator
    }

    /// The configured profile this run opened without, when it could not be
    /// opened: what a surface says instead of naming it.
    pub(crate) fn skipped_primary(&self) -> Option<&str> {
        self.skipped_primary.as_deref()
    }

    /// Why the run may not write its folder, when its shape said so.
    pub(crate) fn held_reason(&self) -> Option<&'static str> {
        self.held
    }

    fn inputs(&self) -> MutexGuard<'_, Option<TurnInputs>> {
        self.inputs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The job request a session's run is created with: the session's name as the
/// job's label and — unless that name is already a run's — its id, and the
/// write scope its folder's shape allows.
///
/// `request.task` is a real, stable label — every helper brief reads it — and
/// never the first message: a prepared run's first message is `run_next_turn`,
/// and that message, not this label, is what the optional tools are advertised
/// from (the root states it as the run's own request on the first turn).
///
/// The request states the origin `session`: a chat session and every `saya ask`
/// open a job, and this is the one place either builds its request, so a
/// `saya job list` can tell them from the CLI's own without asking anybody.
///
/// `taken` is the artifacts root's answer about the session's own name: a
/// session opens a run more than once — a resumed session's next process says
/// the same name the process before it did — and a run's private artifacts are
/// keyed by its job id, so an id already used meets its own snapshot and the
/// run is refused. Such a run states the session's name plus the instant and
/// process that opened it; every other run keeps the plain name, so nothing
/// else about a run's identity moves.
fn request(
    session: &str,
    shape: &WorkspaceShape,
    taken: bool,
) -> Result<CodingJobRequest, CodingError> {
    let id = if taken {
        run_name(session)
    } else {
        session.to_owned()
    };
    let job = JobId::parse(&id).map_err(CodingError::owner)?;
    let task = format!("session {session}");
    CodingJobRequest::new(job, task, write_scope(shape))?.with_origin(JobOrigin::Session)
}

/// The job id a run takes when the session's own name is already a run's: the
/// name, cut to fit, plus the instant and process that opened this run.
fn run_name(session: &str) -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    let suffix = format!("-p{millis}-{}", std::process::id());
    let keep = session.len().min(128 - suffix.len());
    format!("{}{suffix}", &session[..keep])
}

/// The paths a run of this shape may write: the folder itself when nothing holds
/// its lease, and nothing when another owner does or the folder cannot be a
/// root at all — a run that writes nothing is the read-only root the core
/// already knows.
fn write_scope(shape: &WorkspaceShape) -> Vec<String> {
    match shape {
        WorkspaceShape::Writable => vec![".".to_owned()],
        WorkspaceShape::ReadOnlyFiles { .. } | WorkspaceShape::NoWorkspace { .. } => Vec::new(),
    }
}
