//! The plugin registry one chat session's run is opened with.
//!
//! Everything database-specific is the database plugin's: the section of the
//! run's system prompt, the SQL tools, the recall and the decisions their calls
//! take. This module is the one place a chat run's registry is composed, so the
//! surface it activates for and the databases it activates on are stated once.
//!
//! The registry is composed whether or not the session resolved a database: the
//! plugin's own activation rule reads the run's context, so a chat with no
//! connection activates nothing and contributes zero bytes — while the same
//! registry composed on a run that later states a database needs no second
//! composition path.
//!
//! The primary connection is resolved here too, because it is what a session's
//! "yes for this run" means: a SQL call that names no connection is approved as
//! the primary one, so the grant an answer records is the token that call will
//! ask with next time.

use std::sync::Arc;

#[cfg(feature = "databases")]
use crate::agent::tools::CaptureHook;
#[cfg(not(feature = "databases"))]
use crate::commands::coding::{CodingApplication, CodingError, NativeCodingJob, RunPlugins};
use crate::connection::ConnectionRegistry;
use crate::plugins::database::DatabaseBudget;
use saya_config::MemoryMode;

#[cfg(feature = "databases")]
#[path = "compose_plugins_db.rs"]
mod database;
#[cfg(feature = "databases")]
pub(in crate::chat) use database::run_plugins;

/// What a session hands the database plugin once, at composition.
pub(super) struct PluginSetup {
    /// The databases the session resolved, primary first.
    pub(super) connections: ConnectionRegistry,
    /// Whether query rows may reach the model.
    pub(super) allow_query_data: bool,
    /// The session's memory mode, and whether it can honour it.
    pub(super) memory: MemoryMode,
    pub(super) memory_reachable: bool,
    /// The session's query-capture hook.
    #[cfg(feature = "databases")]
    pub(super) capture: Option<CaptureHook>,
    /// The database budget a turn of this run spends once it uses the database:
    /// the chat's `[limits.database]`, or the one-shot ask's override of it.
    pub(super) budget: DatabaseBudget,
    /// The provider the run's post-turn learning pass calls. `None` for a run
    /// that learns nothing: the plugin then attaches no learning source and
    /// `on_turn_finish` announces nothing.
    pub(super) learning: Option<Arc<dyn saya_agent::ChatProvider>>,
    /// The model the learning pass asks for on a side endpoint, else the main
    /// route's side model.
    pub(super) learning_model: Option<String>,
    /// The session's skills. A session with none registers no skills plugin.
    pub(super) skills: Arc<crate::plugins::skills::Skills>,
    /// The editor the session's front can ask to insert text, when its host
    /// has one: a session with none registers no editor plugin.
    pub(super) editor: Option<Arc<dyn super::EditorHost>>,
    /// The user the session's front can ask in words, when its host has one:
    /// a session with none registers no ask plugin.
    pub(super) asker: Option<Arc<dyn super::AskHost>>,
    /// The host's reminders, when it keeps them: a session with none registers
    /// no reminder plugin.
    pub(super) reminders: Option<Arc<dyn super::ReminderHost>>,
    /// What lets the run `remember` a choice: an interactive session with
    /// `[memory] choices` on.
    pub(super) remembering: Option<crate::plugins::memory::Remembering>,
    /// The documents attached to the chat: its tool is offered while there is
    /// one.
    pub(super) documents: Arc<crate::documents::shelf::Shelf>,
    /// The host's hook for structured SQL events, when its front asked for
    /// them: a session with none builds no event.
    pub(super) sql_events: Option<super::db::SqlEvents>,
}

#[cfg(not(feature = "databases"))]
/// The registry a session's run activates its plugins out of: the session's
/// skills, and no database plugin in this build.
pub(super) async fn run_plugins(
    _application: &CodingApplication,
    _job: &NativeCodingJob,
    setup: PluginSetup,
) -> Result<RunPlugins, CodingError> {
    let plugins = crate::plugins::skills::plugin(&setup.skills)
        .into_iter()
        // The editor plugin is last: its one tool is appended after every other,
        // and a front with no editor registers nothing.
        .chain(crate::plugins::editor::plugin(setup.editor))
        // The ask plugin is after the editor's: a later tool is appended, never inserted.
        .chain(crate::plugins::ask_user::plugin(setup.asker))
        .chain(crate::plugins::memory::plugin(
            setup.remembering,
            _job.approval_mode(),
        ))
        .chain(crate::plugins::reminder::plugin(setup.reminders))
        // `read_attachment` is the newest name, so it is the last.
        .chain([crate::plugins::attachment::plugin(setup.documents)])
        .collect::<Vec<_>>();
    let registry = saya_agent::PluginRegistry::new(plugins, &[]).map_err(CodingError::owner)?;
    Ok(RunPlugins {
        registry,
        context: saya_agent::RunContext {
            surface: saya_agent::RunSurface::Chat,
            database_profiles: 0,
        },
        primary: None,
    })
}
