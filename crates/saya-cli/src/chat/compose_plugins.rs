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

use saya_agent::{PluginRegistry, RunContext, RunPlugin, RunSurface};
use saya_config::MemoryMode;
use saya_store::SchemaStore;

use crate::agent::tools::{CaptureHook, DatabaseTools};
use crate::commands::coding::{CodingApplication, CodingError, NativeCodingJob, RunPlugins};
use crate::connection::ConnectionRegistry;
use crate::plugins::database::prompt::ChatPrompt;
use crate::plugins::database::{
    Bound, ChatDatabaseFlags, DatabaseBudget, DatabasePlugin, Family,
    LearningSource as DatabasePluginLearning, RecallSource as DatabasePluginRecall,
};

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
    pub(super) capture: Option<CaptureHook>,
    /// The database budget a turn of this run spends once it uses the database:
    /// the chat's `[limits.database]`, or the one-shot ask's override of it.
    pub(super) budget: DatabaseBudget,
    /// The provider the run's post-turn learning pass calls. `None` for a run
    /// that learns nothing: the plugin then attaches no learning source and
    /// `on_turn_finish` announces nothing.
    pub(super) learning: Option<Arc<dyn saya_agent::ChatProvider>>,
    /// The session's skills. A session with none registers no skills plugin.
    pub(super) skills: Arc<crate::plugins::skills::Skills>,
    /// The editor the session's front can ask to insert text, when its host
    /// has one: a session with none registers no editor plugin.
    pub(super) editor: Option<Arc<dyn super::EditorHost>>,
}

/// The registry a session's run activates its plugins out of, and the context
/// they activate for.
pub(super) async fn run_plugins(
    application: &CodingApplication,
    job: &NativeCodingJob,
    setup: PluginSetup,
) -> Result<RunPlugins, CodingError> {
    let PluginSetup {
        connections,
        allow_query_data,
        memory,
        memory_reachable,
        capture,
        learning,
        budget,
        skills,
        editor,
    } = setup;
    let runtime = job.runtime_config();
    // The section is composed from the connection set the run resolved, once,
    // before the registry is moved into the run: a section re-read per turn
    // would move the request prefix a provider's prompt cache is keyed on. The
    // primary is read from the same set, for the same reason — the run's
    // connections are stated once.
    let prompt = ChatPrompt::of(&connections, memory, memory_reachable);
    let context = run_context(&connections);
    let primary = connections.primary().map(str::to_owned);
    // Whether this run advertises its database family yet, and the evidence
    // that turns it on: the connections it holds, the object names the state
    // store has cached for their profiles, and the one stated allow list. A
    // chat with a profile no longer pays the family's bytes on a request that
    // never asked for it (`plugins::database::family`).
    let family = Arc::new(Family::of(
        Bound::of(&connections)
            .with_objects(cached_objects(application.store(), &connections).await),
        crate::plugins::database::family::stated_by(&runtime.resolved.tools),
    ));
    // What this session's memory mode attaches: the write permission and the
    // observation log the learning pass reads, both absent with memory off.
    let setup_learning = crate::agent::learning::LearningSetup::from(memory);
    // Whether this run has a database side at all: the same fact the plugin's
    // own activation rule reads, taken before the registry moves into the tools.
    let has_profile = !connections.is_empty();
    // The log the tools record the model's own overrides into; the learning
    // pass reads the same one, so an override of a recalled claim is seen.
    let override_log = Arc::new(crate::agent::tools::OverrideLog::new());
    let tools = Arc::new(
        DatabaseTools::with_learning(
            connections,
            runtime.resolved.max_rows,
            allow_query_data,
            Some(application.store().clone()),
            setup_learning.observations.clone(),
        )
        .with_recall_receipt(None, Some(Arc::clone(&override_log))),
    );
    let mut plugin = DatabasePlugin::for_chat(
        Arc::clone(&tools),
        ChatDatabaseFlags {
            allow_query_data,
            // The session keeps the state store the contract tools read and
            // write; no tool of this surface proposes a candidate write.
            has_state_store: true,
            permit_candidate_writes: setup_learning.permit_candidate_writes,
        },
        budget,
        prompt,
        capture,
    )
    .with_family(family);
    // A turn recalls the session's stored knowledge before it is sent, through
    // the one function the chat's turn calls — the same store the session opened,
    // the same bounds its `[memory]` resolved and the same conversation byte
    // budget, over the registry the run's tools query. Off attaches no source at
    // all: nothing is recalled and the turn's receipt stays the empty one. The
    // source states no system prompt because the hook receives only the turn's
    // prompt; the run assembles its system prompt itself, after this point.
    if memory != MemoryMode::Off && has_profile {
        plugin = plugin.with_recall(DatabasePluginRecall::new(
            None,
            allow_query_data,
            runtime.resolved.memory.clone(),
            tools.registry_handle(),
            Some(application.store().clone()),
            runtime.resolved.ai.context_byte_budget,
        ));
    }
    // A turn that produced an answer learns after it, through the one function
    // the chat's turn calls — the same policy the TUI and the plain loop used.
    if let Some(provider) = learning {
        plugin = plugin.with_learning(DatabasePluginLearning::new(
            setup_learning.permit_candidate_writes,
            Arc::clone(&tools),
            setup_learning.observations,
            override_log,
            provider,
            runtime.resolved.ai.side_model().to_owned(),
        ));
    }
    let mut plugins = vec![Arc::new(plugin) as Arc<dyn RunPlugin>];
    // The skills plugin comes after the database plugin, so its one tool is the
    // last name of the list — and a session with no skill registers nothing, so
    // its requests carry no byte of it (`plugins::skills`).
    plugins.extend(crate::plugins::skills::plugin(&skills));
    // The editor plugin is last: its one tool is appended after every other,
    // and a front with no editor registers nothing.
    plugins.extend(crate::plugins::editor::plugin(editor));
    // The chat's plugins declare their own names only, and the core root's names
    // are composed after this point by the run itself; the database plugin
    // filters the core's workspace names out of its own definitions, so no core
    // name can be taken by either.
    let registry = PluginRegistry::new(plugins, &[]).map_err(CodingError::owner)?;
    Ok(RunPlugins {
        registry,
        context,
        primary,
    })
}

/// The run's own context: the chat surface, with the databases it resolved.
fn run_context(connections: &ConnectionRegistry) -> RunContext {
    RunContext {
        surface: RunSurface::Chat,
        database_profiles: connections.len(),
    }
}

/// How many cached object names the evidence rule reads: enough to name every
/// table of an ordinary schema, bounded so a very large one cannot put the
/// session's first request behind a scan of it.
const CACHED_OBJECT_LIMIT: usize = 512;

/// The object names the run's bound profiles have in the state store's cached
/// schema. Every one of them is evidence: a request that names `orders` is
/// database work without ever saying "database".
async fn cached_objects(
    store: &saya_store::SqliteStateStore,
    connections: &ConnectionRegistry,
) -> Vec<String> {
    let mut objects: Vec<String> = Vec::new();
    for (_, entry) in connections.entries() {
        let Some(id) = entry.profile_id.as_deref() else {
            continue;
        };
        let Ok(identity) = saya_types::ProfileIdentity::parse(id) else {
            continue;
        };
        let Some(tree) = store
            .get_schema(identity.as_str())
            .await
            .ok()
            .flatten()
            .map(|cached| cached.schema)
        else {
            continue;
        };
        for database in tree.databases {
            for schema in database.schemas {
                for table in schema.tables {
                    objects.push(table.name);
                    objects.extend(table.columns.into_iter().map(|column| column.name));
                }
            }
        }
    }
    objects.sort();
    objects.dedup();
    objects.truncate(CACHED_OBJECT_LIMIT);
    objects
}
