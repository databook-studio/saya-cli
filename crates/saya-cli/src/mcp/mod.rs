//! `saya mcp serve`: a stdio MCP server over the same typed
//! operations the CLI uses, with the same policy paths — bounded reads, the
//! startup allowlist, and the data-sharing gate. [`policy`] holds the bounds
//! and the allowlist; [`transport`] is the bounded stdio bridge; [`tools`]
//! is the tool dispatch; [`schema_tool`], [`query_tool`], [`context_tools`], and
//! [`replay_tools`] are the bodies. stdout carries protocol frames only;
//! logs go to stderr.

pub(crate) mod auth_command;
#[cfg(feature = "databases")]
mod catalog;
pub(crate) mod client;
#[cfg(feature = "databases")]
mod connect_deadline;
#[cfg(feature = "databases")]
mod connector;
#[cfg(feature = "databases")]
mod context;
#[cfg(feature = "databases")]
mod context_tools;
#[cfg(feature = "databases")]
mod line_gate;
mod list;
pub(crate) mod oauth;
#[cfg(feature = "databases")]
mod policy;
#[cfg(feature = "databases")]
mod query_cancellation;
#[cfg(feature = "databases")]
mod query_tool;
#[cfg(feature = "databases")]
mod replay_cancellation;
#[cfg(feature = "databases")]
mod replay_tools;
#[cfg(feature = "databases")]
mod schema_tool;
#[cfg(feature = "databases")]
mod server;
#[cfg(feature = "databases")]
mod tools;
#[cfg(feature = "databases")]
mod transport;

#[cfg(feature = "databases")]
#[cfg(test)]
mod mcp_tests;

#[cfg(feature = "databases")]
use std::path::Path;

#[cfg(feature = "databases")]
use crate::{cli::GlobalOptions, config};

#[cfg(feature = "databases")]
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
