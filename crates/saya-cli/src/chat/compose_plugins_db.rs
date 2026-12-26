//! The plugin registry one chat session's run is opened with, database plugin
//! included.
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

use super::PluginSetup;
use crate::agent::tools::DatabaseTools;
use crate::commands::coding::{CodingApplication, CodingError, NativeCodingJob, RunPlugins};
use crate::connection::ConnectionRegistry;
use crate::plugins::database::prompt::ChatPrompt;
use crate::plugins::database::{
    Bound, ChatDatabaseFlags, DatabasePlugin, Family, LearningSource as DatabasePluginLearning,
    RecallSource as DatabasePluginRecall,
};

/// The registry a session's run activates its plugins out of, and the context
/// they activate for.
pub(in crate::chat) async fn run_plugins(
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
        learning_model,
        budget,
        skills,
        editor,
        asker,
        reminders,
        remembering,
        documents,
        sql_events,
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
    let setup_learning = crate::agent::db::learning::LearningSetup::from(memory);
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
    if let Some(sql_events) = sql_events {
        plugin = plugin.with_sql_events(sql_events);
    }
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
            learning_model.unwrap_or_else(|| runtime.resolved.ai.side_model().to_owned()),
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
    // The ask plugin follows it, for the same reason.
    plugins.extend(crate::plugins::ask_user::plugin(asker));
    plugins.extend(crate::plugins::memory::plugin(
        remembering,
        job.approval_mode(),
    ));
    plugins.extend(crate::plugins::reminder::plugin(reminders));
    // `read_attachment` is the newest name, so it is the last.
    plugins.push(crate::plugins::attachment::plugin(documents));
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
