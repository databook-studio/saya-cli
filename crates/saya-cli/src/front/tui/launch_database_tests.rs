//! The header's database facts: dialect from the profile, count from the cache.

use std::collections::BTreeMap;
use std::path::PathBuf;

use saya_store::{SchemaStore, SqliteStateStore};
use saya_types::{DatabaseProfile, SchemaTree};

use super::database_facts;
use crate::config::runtime::RuntimeConfig;

fn scratch(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("tmp-launch-database-{name}"));
    std::fs::create_dir_all(&root).expect("scratch directory");
    root
}

fn profile() -> DatabaseProfile {
    DatabaseProfile::Sqlite {
        path: "demo.sqlite3".to_owned(),
        read_only: true,
    }
}

fn runtime(root: &std::path::Path, bound: bool) -> RuntimeConfig {
    let mut runtime = crate::load_with_sources(
        &crate::GlobalOptions::default(),
        root,
        root,
        BTreeMap::new(),
    )
    .expect("a runtime resolves from an empty configuration");
    if bound {
        runtime.resolved.profile_name = Some("demo".to_owned());
        runtime.resolved.profile = Some(profile());
    }
    runtime
}

fn tree(tables: &[&str]) -> SchemaTree {
    let tables: Vec<serde_json::Value> = tables
        .iter()
        .map(|name| serde_json::json!({"name": name}))
        .collect();
    serde_json::from_value(serde_json::json!({
        "databases": [{"name": "main", "schemas": [{"name": "main", "tables": tables}]}]
    }))
    .expect("a schema tree")
}

#[tokio::test]
async fn a_profile_never_read_names_its_dialect_and_no_count() {
    let root = scratch("unread");
    let store = SqliteStateStore::new(root.join("state-unread.sqlite3"));
    let found = database_facts(&runtime(&root, true), &store).await.unwrap();
    assert_eq!(
        (found.name.as_str(), found.dialect.as_str(), found.tables),
        ("demo", "sqlite", None)
    );
}

#[tokio::test]
async fn a_cached_schema_gives_the_count() {
    let root = scratch("cached");
    let store = SqliteStateStore::new(root.join("state-cached.sqlite3"));
    let runtime = runtime(&root, true);
    let identity =
        crate::profile_identity::profile_identity("demo", &profile(), &runtime.cache_scope);
    store
        .upsert_schema(identity.as_str(), &tree(&["orders", "customers"]))
        .await
        .expect("the schema is cached");
    let found = database_facts(&runtime, &store).await.unwrap();
    assert_eq!(found.tables, Some(2));
    assert_eq!(found.dialect, "sqlite");
}

#[tokio::test]
async fn no_profile_means_no_database() {
    let root = scratch("none");
    let store = SqliteStateStore::new(root.join("state-none.sqlite3"));
    assert!(
        database_facts(&runtime(&root, false), &store)
            .await
            .is_none()
    );
}
