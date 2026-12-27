//! Opening one session: the run composed exactly as the full-screen surface
//! composes its own, over the record it claims, with this protocol's front.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::sync::Arc;

use saya_agent::ApprovalPolicy;

use super::db::{self, HostConnections};
use super::front::AcpFront;
use super::modes;
use super::peer::Peer;
use super::record::Record;
use super::schema::Offers;
use super::server::{Out, Settings};
use super::session::Session;
use super::updates::Chunks;
use crate::agent::turn_config::PromptOverrides;
use crate::chat::ChatFront;
use crate::interactive::session::line_chat::{LineSession, open_surface};
use crate::interactive::session::tasks::SessionTasks;
use crate::plugins::database::DatabaseBudget;
use crate::render::RenderFormat;

/// Whether a session is new or one a record already holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    Fresh,
    Load,
}

/// The facts a session's run is composed from. The mode is `ask`, and calls
/// that need approval are put to the editor, so this surface can prompt.
pub(super) fn line_session(
    settings: &Settings,
    id: &str,
    cwd: &Path,
) -> Result<LineSession, String> {
    let runtime = (settings.runtime)(cwd)?;
    let budget = DatabaseBudget::of(&runtime);
    Ok(LineSession {
        session: id.to_owned(),
        folder: Some(cwd.to_path_buf()),
        runtime: Arc::new(runtime),
        store: settings.store.clone(),
        mode: ApprovalPolicy::Ask,
        plan: false,
        overrides: PromptOverrides::default(),
        format: RenderFormat::Text,
        sink: None,
        budget,
        can_prompt: true,
        grants: saya_agent::SessionGrants::default(),
        state_root: settings.state_root.clone(),
        cancellation: None,
        tasks: Some(SessionTasks::default()),
        facts: None,
        seed: Vec::new(),
        skills: Arc::new(crate::plugins::skills::Skills::load_with(
            &settings.config_home,
            Some(cwd),
            &crate::plugins::packages::session::headless(&settings.config_home, Some(cwd)),
        )),
        typed: Some(Arc::default()),
        documents: Default::default(),
    })
}

/// Composes and opens a session over `cwd`, which the caller checked exists.
/// The session's record is claimed first, as every surface claims one.
/// `offers` is what the client advertised it can take; `host` is the
/// connections it provided for this session, when it provided any.
pub(super) async fn open(
    settings: &Settings,
    (out, peer): (Out, Arc<Peer>),
    (id, cwd, start): (String, &Path, Start),
    (offers, host): (Offers, Option<HostConnections>),
) -> Result<Session, String> {
    let mut parts = line_session(settings, &id, cwd)?;
    db::apply(&mut parts, host.as_ref());
    let fresh = matches!(start, Start::Fresh);
    let mut record = match start {
        Start::Fresh => Record::fresh(&settings.session_dir, &id, &parts.runtime, cwd).await?,
        Start::Load => Record::existing(&settings.session_dir, &id, &parts.runtime).await?,
    };
    // `[ai.roles]`: a fresh session opens on its build endpoint; a loaded one
    // keeps the route it was saved on, with that route's own key.
    let resolver = saya_config::MapSecretResolver::new(parts.runtime.secret_values.clone())
        .with_key_store(Arc::clone(&settings.keys));
    if fresh {
        let build = crate::interactive::session::phase::Phase::Build;
        crate::interactive::session::phase::open(
            &mut record.state,
            build,
            &parts.runtime.resolved,
            &resolver,
        );
    } else {
        crate::interactive::session::phase::rebind(&mut record.state, &parts.runtime.resolved);
    }
    let overrides = record.state.prompt_overrides();
    if overrides.endpoint_profile.is_some() || overrides.side_endpoint.is_some() {
        parts = parts.over(overrides);
    }
    parts.facts = Some(Arc::clone(&record.facts));
    parts.seed = record.state.replayed_pairs();
    // Never wider than `ask`: a recorded bypass was clamped by the record.
    parts.mode = record
        .state
        .approval_mode
        .parse()
        .unwrap_or(ApprovalPolicy::Ask);
    let tasks = parts.tasks.clone().unwrap_or_default();
    tasks.replace(record.state.task_list.clone());
    record.state.skills = Arc::clone(&parts.skills);
    record.state.typed = parts.typed.clone().unwrap_or_default();
    let runtime = Arc::clone(&parts.runtime);
    let thinking = runtime.resolved.ai.show_thinking;
    let kids = super::children::Children::new(
        (out.clone(), offers.titles),
        &id,
        settings.session_dir.clone(),
        record.state.redacted(),
    );
    let front = Arc::new(AcpFront::new(
        Chunks::new(out, &id),
        thinking,
        peer,
        &id,
        offers,
    ));
    let kids = Arc::new(kids);
    front.set_children(Arc::clone(&kids));
    front.watch(tasks.clone(), Arc::clone(&record.state.typed));
    front.number_calls_after(super::kept_steps::last_call_number(&record.state.turns));
    front.set_window(crate::chat::window_tokens(&runtime, &record.state.model));
    let opened = open_surface(
        parts,
        &record.opening(),
        Arc::clone(&front) as Arc<dyn ChatFront>,
    )
    .await?;
    let line = opened.into_line();
    // The same packages the skills loaded, as the third source of commands;
    // their notices were already said once, so this read is quiet.
    let commands = crate::slash::user_commands::load_with(
        &settings.config_home,
        Some(&cwd.join(".saya").join("commands")),
        &crate::plugins::packages::session::quiet(&settings.config_home, Some(cwd)),
    );
    let chat = line
        .chat()
        .ok_or_else(|| "the session's run could not be opened".to_owned())?;
    let mode = line
        .mode_cell()
        .ok_or_else(|| "the session's run has no mode".to_owned())?;
    let want = modes::id_of(mode.get());
    let connections = db::status(host.as_ref(), &front.take_skipped());
    let keys = Arc::clone(&settings.keys);
    let seen = Arc::clone(&runtime);
    let mut offered =
        tokio::task::spawn_blocking(move || super::setup_catalog::switchable(&seen, keys.as_ref()))
            .await
            .unwrap_or_default();
    // The provider the session opened on stays a choice after it is left.
    let opened_on = record
        .state
        .provider_preset
        .clone()
        .unwrap_or_else(|| record.state.provider.clone());
    if !offered.contains(&opened_on) {
        offered.insert(0, opened_on);
    }
    let allow_bypass = crate::config::runtime::allow_bypass_in_editors(&runtime);
    let session = Session {
        allow_bypass,
        offered,
        id,
        planning: Cell::new(None),
        plan: RefCell::new(None),
        phase_want: Cell::new(None),
        escalated: RefCell::new(None),
        live: RefCell::default(),
        chat: RefCell::new(chat),
        mode: RefCell::new(mode),
        want: Cell::new(want),
        front,
        line: RefCell::new(line),
        run: RefCell::default(),
        record: RefCell::new(record),
        tasks,
        children: kids,
        mcp_off: RefCell::default(),
        runtime,
        cwd: cwd.to_path_buf(),
        connections,
        commands,
        busy: Cell::new(false),
        holds: settings.holds.clone(),
        titled: Cell::new(false),
        stopped: Default::default(),
        titles: offers.titles,
        title_task: RefCell::default(),
        told: RefCell::default(),
    };
    session.rebind();
    Ok(session)
}
