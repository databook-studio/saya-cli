//! The throwaway folder, config and runtime a scripted surface fixture opens
//! over, split from [`super::surface_fixture_launch`]: the database profile it
//! may configure and the runtime that points at the scripted provider.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::surface_fixture::MODEL;
use crate::GlobalOptions;
use crate::commands::coding::parent_turn_provider::Scripted;
use crate::config::runtime::RuntimeConfig;
use crate::load_with_sources;

/// The profile a database fixture configures.
pub(crate) const DATABASE: &str = "demo";

/// The profile a database fixture states as the configured default, so the
/// profile `/connect` names is configured but not the one the run opens on.
const DEFAULT_PROFILE: &str = "other";

/// Whether the fixture configures a database profile, and whether the session
/// starts on it: what `/connect` moves, and what `/privacy` changes once the
/// family is on.
#[derive(Clone, Copy)]
pub(super) enum Profile {
    None,
    /// Two profiles, the default one: the session `/connect` starts on.
    Configured,
    /// Two profiles, the fixture's database selected: a session whose run
    /// starts connected.
    Selected,
}

/// The throwaway database a database fixture's profile points at: a real,
/// empty SQLite file, so the profile opens rather than being skipped.
async fn database(root: &Path) -> PathBuf {
    let path = root.join("data.sqlite3");
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);
    let pool = sqlx::SqlitePool::connect_with(options)
        .await
        .expect("the fixture database opens");
    sqlx::query("CREATE TABLE fixture (id INTEGER)")
        .execute(&pool)
        .await
        .expect("the fixture schema writes");
    pool.close().await;
    path
}

/// The folders and runtime one fixture opens over.
pub(super) struct Prepared {
    pub(super) root: PathBuf,
    pub(super) folder: PathBuf,
    pub(super) runtime: Arc<RuntimeConfig>,
}

/// Lays out the throwaway root and resolves a runtime that reaches `provider`
/// (and `planner`, when a plan role is stated).
pub(super) async fn prepare(
    label: &str,
    profile: Profile,
    provider: &Scripted,
    planner: Option<&Scripted>,
) -> Prepared {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("tmp-surface-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the fixture root creates");
    let root = root.canonicalize().expect("the fixture root resolves");
    let folder = root.join("repo");
    fs::create_dir(&folder).expect("the fixture folder creates");
    let programs = root.join("programs");
    fs::create_dir(&programs).expect("the fixture program directory creates");
    let config_home = root.join("config");
    fs::create_dir_all(&config_home).expect("the fixture config directory creates");
    // A database fixture states its profiles where the launch reads one: two of
    // them, so the default the run opens on is not the one `/connect` names —
    // the runtime resolves a lone profile as the default, which would leave a
    // `/connect` nothing to move.
    let options = match profile {
        Profile::None => GlobalOptions::default(),
        Profile::Configured | Profile::Selected => {
            let database = database(&root).await;
            let connections = config_home.join("connections.toml");
            let entry = |name: &str| {
                format!(
                    "[profiles.{name}]\ntype = 'sqlite'\npath = '{}'\n",
                    database.display()
                )
            };
            fs::write(
                &connections,
                format!("{}{}", entry(DATABASE), entry(DEFAULT_PROFILE)),
            )
            .expect("the fixture connections file writes");
            GlobalOptions {
                connections: Some(connections),
                profile: Some(DEFAULT_PROFILE.to_owned()),
                ..GlobalOptions::default()
            }
        }
    };
    let mut runtime = load_with_sources(&options, &folder, &config_home, BTreeMap::new())
        .expect("the fixture resolves a runtime");
    runtime.resolved.ai.provider = saya_config::AiProvider::OpenaiCompatible;
    runtime.resolved.ai.model = MODEL.into();
    runtime.resolved.ai.base_url = Some(provider.endpoint.clone());
    runtime.resolved.ai.api_key = None;
    runtime.resolved.ai.retry_delays_ms.clear();
    runtime.resolved.ai.timeout_seconds = 10;
    runtime.resolved.ai.idle_timeout_seconds = 10;
    runtime.resolved.ai.max_output_tokens = Some(4096);
    runtime.resolved.ai.context_window_tokens = Some(128_000);
    let effective = runtime
        .resolved
        .endpoints
        .get_mut(saya_config::ORCHESTRATOR_ROLE)
        .expect("the runtime resolves an orchestrator endpoint");
    // The endpoint an orchestrating turn reaches: the same scripted server, and
    // no model of its own — the session's own model is the one a request names,
    // which is what a `/model` change moves.
    effective.provider = saya_config::AiProvider::OpenaiCompatible;
    effective.base_url = Some(provider.endpoint.clone());
    effective.api_key = None;
    if let Some(planner) = planner {
        let mut plan = runtime.resolved.endpoints[saya_config::ORCHESTRATOR_ROLE].clone();
        plan.name = "planner".into();
        plan.model = "plan-model".into();
        plan.base_url = Some(planner.endpoint.clone());
        runtime.resolved.endpoints.insert("planner".into(), plan);
        runtime.resolved.roles.plan = Some("planner".into());
    }
    let runtime = Arc::new(runtime);
    Prepared {
        root,
        folder,
        runtime,
    }
}
