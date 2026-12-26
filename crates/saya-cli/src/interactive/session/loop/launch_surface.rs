// The full-screen surface's launch: the session's state decides the model, the
// line front's own composition opens the one run, and the loop runs on the real
// terminal until the operator leaves.
//
// **The run is open before the first message.** `run_surface` awaits
// `open_surface` — the opener the line loop's first message also asks — before
// it hands the loop the session it drives, so the surface's first send is a turn
// of a run that already exists and never a composition: what the line front now
// gets by preparing at the prompt, this surface has always had by opening at
// launch. A record the launch opens read-only gets the run it prepares
// (`line_chat::begin`), so there is no surface state in which the first message
// pays for the composition.
//
// Nothing here is a second session: the folder rule, the grants, the budget, the
// seed and the record's own resume decision are the line front's
// (`line_chat::open_surface`), and the builders below state only what the
// surface itself needs — the model it opens on, the facts every frame is painted
// with, the record its run is opened for, and the parts it is composed from.
use std::sync::Mutex;
use std::time::Instant;

use crate::front::tui::direct_run::DirectDeps;
use crate::front::tui::jobs_open::JobDeps;
use crate::front::tui::run_draw::Facts;
use crate::front::tui::{LiveRuntime, Model, OpsDeps, Surface, channel, run as run_loop};
use crate::interactive::session::line_chat::open_surface;

/// What a launch hands the surface: the session its run is composed from, and
/// the record the one opener reads the resume decision from.
pub(crate) struct Composed {
    pub(crate) parts: crate::interactive::session::line_chat::LineSession,
    pub(crate) record: saya_store::RedactedSession,
}

/// Everything the surface is started with: the session it opens, the model it
/// opens on, what its commands need, and the configuration and session state a
/// reload moves. A struct rather than ten positional parameters, so the launch
/// reads by name.
pub(super) struct SurfaceLaunch {
    pub(super) composed: Composed,
    pub(super) model: Model,
    pub(super) facts: Facts,
    pub(super) direct: Arc<DirectDeps>,
    pub(super) commands: crate::slash::user_commands::UserCommands,
    pub(super) metrics: Option<Arc<crate::local_metrics::LocalMetrics>>,
    pub(super) entered: Instant,
    /// The launch's own options: `/reload`'s same-launch re-read, and the flow
    /// the guided setup runs.
    pub(super) options: GlobalOptions,
    /// The configuration in force, shared with `direct`.
    pub(super) runtime: Arc<LiveRuntime>,
    /// The session's state, shared with the launch: a reload re-seeds it.
    pub(super) state: Arc<Mutex<SessionState>>,
    /// What opening a job needs from the launch (`/start`, `02` §8).
    pub(super) jobs: Arc<JobDeps>,
    /// What the surface's command table reads besides the run: the session's
    /// own stores, policy, journal, universe and recovery handle.
    pub(super) ops: crate::front::tui::ops::OpsParts,
}

/// Runs the surface over the launch's parts, and nothing on the terminal once it
/// returns: the run is composed and opened on this thread, and the loop enters
/// and leaves the terminal itself.
pub(super) fn run_surface(launch: SurfaceLaunch) -> Result<(), Box<dyn std::error::Error>> {
    let SurfaceLaunch {
        composed,
        model,
        facts,
        direct,
        jobs,
        commands,
        metrics,
        entered,
        options,
        runtime: live,
        state,
        ops,
    } = launch;
    let Composed { parts, record } = composed;
    let (msgs, queue) = channel();
    let front = Arc::new(crate::front::tui::run_front::Forward::new(msgs.clone()));
    // The session's books and the window its model is known to have: a settled
    // turn folds into the first, and the status row's meter divides by the
    // second — an unknown window shows no meter at all.
    let window = crate::front::tui::live::context_window(&live.current(), &live.current().resolved.ai.model);
    front.watch(Arc::clone(&state), window);
    front.set_cost_policy(
        live.current().resolved.prices.clone(),
        live.current().resolved.ui_status_cost,
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        // The root this session's job records live under, when the launch stated
        // one of its own: a resume looks for a record's folder lease there.
        let state_root = parts.state_root.clone();
        // What the header says of the database: the profile's dialect, and the
        // table count when a schema is cached. Read once, before the first
        // frame, from the store the launch already holds.
        let mut facts = facts;
        facts.database =
            crate::front::tui::launch_database::database_facts(&live.current(), &ops.state_db)
                .await;
        // The profile the launch configured and the run could not open: the
        // session opened anyway, with no database attached, and said so in the
        // transcript (`session_run`'s notice). The status line names what the
        // run is talking to, so it names the absence rather than the profile.
        let opened = open_surface(
            parts,
            &record,
            Arc::clone(&front) as Arc<dyn crate::chat::ChatFront>,
        )
        .await
        .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
        let mut model = model;
        // The composer's history is the file today's surface keeps: the ring is
        // loaded once, here at launch, so the first `↑` recalls the lines an
        // earlier session submitted (`SAYA_HISTORY` still turns it off).
        model.open_history();
        // The line the surface drives: the run the launch opened, and the
        // transcript, compaction and rollover the line front holds — so a
        // `/clear`, a `/compact` or a `/rotate` moves the run the operator is
        // talking to, and a turn waits for one that is still running.
        let allow_bypass = model.allow_bypass;
        let line = Arc::new(crate::front::tui::line_surface::SurfaceLine::new(
            opened.into_line(),
            Arc::clone(&front),
        ));
        if let Some(skipped) = line.skipped_primary()
            && model.database.as_deref() == Some(skipped.as_str())
        {
            model.database = None;
        }
        let deps = Arc::new(OpsDeps::new(
            crate::chat::ChatOps::new(
                line.run_port().expect("the launch's run has a port"),
                line.context(allow_bypass).expect("the launch's run has a mode cell"),
            ),
            commands.clone(),
            Arc::clone(&live),
            Arc::clone(&state),
            ops,
        ));
        run_loop(Surface {
            model,
            msgs,
            queue,
            front,
            line,
            deps,
            direct,
            jobs,
            runtime: live,
            state,
            options,
            facts,
            metrics,
            entered,
            state_root,
        })
        .await
        .map_err(|error| -> Box<dyn std::error::Error> { error.into() })
    })
}

/// The session this surface's run is composed from: the session's own folder,
/// mode, overrides, grants, budget and seed — every fact the plain loop's first
/// message states, stated here once — and the record that message's opener reads.
pub(crate) fn surface_parts(
    state: &crate::interactive::session::state::SessionState,
    session: &crate::interactive::session::runtime::SessionRuntime,
    runtime: &crate::config::runtime::RuntimeConfig,
    state_db: &saya_store::SqliteStateStore,
    format: crate::render::RenderFormat,
) -> Composed {
    // The session's live task list: the cell the run's `checklist` writes
    // through, re-seeded from the record exactly as the plain loop re-seeds it.
    let tasks = session.universe().tasks();
    tasks.replace(state.task_list.clone());
    // The folder the run is composed over: the session's own, and only when it
    // bound one. A session that bound none composes a run with no workspace at
    // all (`session_host`), never one over the folder the process was started
    // in.
    let folder = session.root().map(std::path::Path::to_path_buf);
    let parts = crate::interactive::session::line_chat::LineSession {
            session: state.id.clone(),
            folder,
            runtime: Arc::new(runtime.clone()),
            store: state_db.clone(),
            mode: state
                .approval_mode
                .parse()
                .unwrap_or(saya_agent::ApprovalPolicy::Ask),
            plan: state.agent_mode_parsed() == saya_agent::AgentMode::Plan,
            overrides: state.prompt_overrides(),
            format,
            // The surface renders its turns itself: no sink is stated.
            sink: None,
            budget: crate::plugins::database::DatabaseBudget::of(runtime),
            can_prompt: true,
            grants: session.policy().grants().clone(),
            state_root: None,
            cancellation: None,
            tasks: Some(tasks),
            facts: Some(crate::chat::SessionFacts::of(
                state,
                session.universe().workspace(),
            )),
            seed: state.replayed_pairs(),
            skills: std::sync::Arc::clone(&state.skills),
            typed: Some(std::sync::Arc::clone(&state.typed)),
            documents: Default::default(),
    };
    // A session that opened on a phase's endpoint composes its run over that
    // endpoint's settings, so a compaction reads the route the turns run on.
    let overrides = state.prompt_overrides();
    let parts = if overrides.endpoint_profile.is_some() || overrides.side_endpoint.is_some() {
        parts.over(overrides)
    } else {
        parts
    };
    Composed {
        record: surface_record(state),
        parts,
    }
}

/// The record this launch resumed, as the one opener reads it: the session's own
/// record, with its compaction summary restored — the save drops it (the chat
/// session states it), and what a run may carry depends on it.
pub(super) fn surface_record(
    state: &crate::interactive::session::state::SessionState,
) -> saya_store::RedactedSession {
    let mut record = state.redacted();
    record.compaction_summary = state.compaction_summary.clone();
    record
}

/// The model the surface opens on: the session's mode, its bypass gate, the
/// database it talks to, and whether the record is a runless one (`04` §8: a
/// record with no link is a 0.5.0 record, which opens read-only and prepares a
/// run on the next message).
pub(super) fn surface_model(
    state: &crate::interactive::session::state::SessionState,
    fresh: bool,
    resolved: &saya_config::ResolvedConfig,
) -> Model {
    Model {
        mode: crate::interactive::session::permissions::mode::current(state).unwrap_or_default(),
        allow_bypass: state.allow_bypass,
        database: state.profile.clone(),
        read_only_record: !fresh && state.run.is_none(),
        notify: Some(crate::front::tui::Notify {
            enabled: resolved.ui_notifications,
            after: std::time::Duration::from_secs(resolved.ui_notify_after_seconds),
        }),
        ..Model::default()
    }
}

/// The facts every frame is painted with: the workspace this session bound, the
/// posture its launch derived — the same view the old status bar reads, so the
/// two surfaces state it in one place — the trust question when it is still
/// open, and the token column the launch resolved once from its environment.
pub(super) fn surface_facts(
    state: &crate::interactive::session::state::SessionState,
    trust_pending: bool,
    scheme: crate::front::tui::theme::Scheme,
) -> Facts {
    let view = crate::interactive::session_prompt::status_segments(state);
    Facts {
        untrusted: trust_pending,
        workspace: view.workspace_root,
        model: view.model,
        host_unsandboxed: view.host_composed,
        sharing: view.sharing_on,
        invocables: crate::front::tui::invocables::Invocables::of(
            &state.user_commands,
            &state.skills,
        ),
        entries: crate::front::tui::view::empty_suggestions::top_level(
            state.workspace_root.as_deref(),
        ),
        scheme,
        ..Facts::default()
    }
}
