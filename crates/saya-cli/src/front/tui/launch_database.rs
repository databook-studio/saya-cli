//! What the launch knows of the session's database for the header: its dialect,
//! from the profile, and its table count, from the cached schema when one
//! exists.
//!
//! No connection is opened here. A profile that has never been read has no
//! cached schema, so its count is unknown and the header names the dialect
//! alone — never an empty dialect or a count of zero it has not read.

use saya_store::{SchemaStore, SqliteStateStore};
use saya_types::SchemaTree;

use super::view::Database;
use crate::config::runtime::RuntimeConfig;

/// The database the configuration binds, as the header names it, or `None`
/// when no profile is bound.
pub(crate) async fn database_facts(
    runtime: &RuntimeConfig,
    store: &SqliteStateStore,
) -> Option<Database> {
    let name = runtime.resolved.profile_name.as_deref()?;
    let profile = runtime.resolved.profile.as_ref()?;
    let tables = cached_tree(runtime, store)
        .await
        .map(|tree| table_count(&tree));
    Some(Database {
        name: name.to_owned(),
        dialect: profile.dialect().as_str().to_owned(),
        tables,
    })
}

/// The most table names the `@` list holds.
pub(crate) const MAX_TABLE_NAMES: usize = 500;

/// The cached schema's table names, sorted and bounded, for the `@` list: empty
/// when no profile is bound or its schema has never been read. No connection is
/// opened.
pub(crate) async fn table_names(runtime: &RuntimeConfig, store: &SqliteStateStore) -> Vec<String> {
    let Some(tree) = cached_tree(runtime, store).await else {
        return Vec::new();
    };
    let mut names: Vec<String> = tree
        .databases
        .iter()
        .flat_map(|database| &database.schemas)
        .flat_map(|schema| &schema.tables)
        .map(|table| table.name.clone())
        .collect();
    names.sort();
    names.dedup();
    names.truncate(MAX_TABLE_NAMES);
    names
}

/// The bound profile's cached schema, when there is one.
async fn cached_tree(runtime: &RuntimeConfig, store: &SqliteStateStore) -> Option<SchemaTree> {
    let name = runtime.resolved.profile_name.as_deref()?;
    let profile = runtime.resolved.profile.as_ref()?;
    let identity = crate::profile_identity::profile_identity(name, profile, &runtime.cache_scope);
    let cached = store.get_schema(identity.as_str()).await.ok().flatten()?;
    Some(cached.schema)
}

/// Every table the tree holds, across its databases and schemas.
fn table_count(tree: &SchemaTree) -> usize {
    tree.databases
        .iter()
        .flat_map(|database| &database.schemas)
        .map(|schema| schema.tables.len())
        .sum()
}

#[cfg(test)]
#[path = "launch_database_tests.rs"]
mod tests;
