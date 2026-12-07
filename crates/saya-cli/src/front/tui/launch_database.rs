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
    let identity = crate::profile_identity::profile_identity(name, profile, &runtime.cache_scope);
    let tables = store
        .get_schema(identity.as_str())
        .await
        .ok()
        .flatten()
        .map(|cached| table_count(&cached.schema));
    Some(Database {
        name: name.to_owned(),
        dialect: profile.dialect().as_str().to_owned(),
        tables,
    })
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
