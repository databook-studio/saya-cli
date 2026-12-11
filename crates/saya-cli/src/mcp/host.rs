//! The `saya mcp serve` server: its modules and the entry that runs it. A
//! build without the `databases` feature compiles `host_none.rs`, which has no
//! server.

#[path = "catalog.rs"]
pub(crate) mod catalog;
#[path = "connect_deadline.rs"]
pub(crate) mod connect_deadline;
#[path = "connector.rs"]
pub(crate) mod connector;
#[path = "context.rs"]
pub(crate) mod context;
#[path = "context_tools.rs"]
pub(crate) mod context_tools;
#[path = "line_gate.rs"]
pub(crate) mod line_gate;
#[cfg(test)]
#[path = "mcp_tests.rs"]
mod mcp_tests;
#[path = "policy.rs"]
pub(crate) mod policy;
#[path = "query_cancellation.rs"]
pub(crate) mod query_cancellation;
#[path = "query_tool.rs"]
pub(crate) mod query_tool;
#[path = "replay_cancellation.rs"]
pub(crate) mod replay_cancellation;
#[path = "replay_tools.rs"]
pub(crate) mod replay_tools;
#[path = "schema_tool.rs"]
pub(crate) mod schema_tool;
#[path = "server.rs"]
pub(crate) mod server;
#[path = "tools.rs"]
pub(crate) mod tools;
#[path = "transport.rs"]
pub(crate) mod transport;

use std::path::Path;

use crate::{cli::GlobalOptions, config};

/// Run `saya mcp serve` to completion and return the process exit code.
///
/// Config resolution is the same `config::runtime::load` every subcommand
/// runs. The profile allowlist is the serve-local `--profile` values, else
/// the pre-subcommand `--profile`, else the configured default profile, else
/// none; the first serve-local value also seeds the active-profile slot so a
/// multi-profile allowlist resolves on a config with no default, and any
/// unknown name is refused by the same resolve path every other subcommand
/// uses.
pub(crate) fn serve(
    options: &GlobalOptions,
    profiles: Vec<String>,
) -> Result<i32, Box<dyn std::error::Error>> {
    let mut options = options.clone();
    if options.profile.is_none()
        && let Some(first) = profiles.first()
    {
        options.profile = Some(first.clone());
    }
    let runtime = config::runtime::load(&options, Path::new("."))?;
    let policy = policy::ServePolicy::resolve(&runtime, &profiles, options.profile.as_deref())?;
    let allowlist = policy
        .allowlist()
        .iter()
        .map(|profile| format!("{} ({})", profile.name, profile.dialect))
        .collect::<Vec<_>>()
        .join(", ");
    eprintln!(
        "saya mcp: profiles: {}; data sharing: {}",
        if allowlist.is_empty() {
            "(none)".to_owned()
        } else {
            allowlist
        },
        if policy.allow_data_sharing() {
            "allowed"
        } else {
            "off"
        },
    );
    // The store is the one state DB every other subcommand uses: audits,
    // schema caches, contracts, and saved investigations are shared with the
    // CLI surfaces, not forked.
    let store = saya_store::SqliteStateStore::new(crate::state_path::state_db_path());
    let context = context::McpContext {
        runtime,
        store,
        replay_slot: tokio::sync::Mutex::new(()),
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(server::run(policy, context))
}
