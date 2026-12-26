//! The `saya setup` engine: draft → plan → commit with private backups and a
//! recoverable interruption marker.
//!
//! Pure: no terminal I/O, no prompts, no network. The adapters (the clap
//! command, the interactive flow, the probes) live outside this module
//! and drive it through [`plan`] and [`commit`].

pub(crate) mod ai_settings;
mod atomic;
pub(crate) mod cloud_route;
mod commit;
pub(crate) mod draft;
mod plan;
mod recover;
mod render;
mod render_cloud;
mod restore;
mod shown_base_url;
mod toml_entry;
pub(crate) mod user_ai;
pub(crate) mod user_mcp;
pub(crate) mod user_permissions;
pub(crate) mod user_profiles;
pub(crate) mod user_spending;
mod user_spending_edit;
pub(crate) mod user_web_search;
pub(crate) mod web_search_rules;
pub(crate) use shown_base_url::shown_base_url;
mod user_routes;

// The adapters: the interactive flow and its steps, the prompts and the
// question sets, the probes, and the review renderer. The engine above stays
// pure; everything terminal-shaped lives in these.
pub(crate) mod flow;
mod flow_commit;
pub(crate) mod flow_options;
mod flow_probe;
mod flow_recover;
mod pending_key;
pub(crate) mod probe;
pub(crate) mod probe_code;
#[cfg(feature = "databases")]
mod probe_database;
pub(crate) mod probe_provider;
mod prompt;
mod prompt_cloud;
#[cfg(feature = "databases")]
mod prompt_database;
mod prompt_local;
pub(crate) mod prompt_provider;
#[cfg(feature = "databases")]
mod prompt_snowflake;
#[cfg(feature = "databases")]
mod prompt_warehouse;
mod review;

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;

#[cfg(feature = "databases")]
#[cfg(test)]
#[path = "flow_tests.rs"]
mod flow_tests;

#[cfg(test)]
#[path = "prompt_local_tests.rs"]
mod prompt_local_tests;

#[cfg(test)]
#[path = "user_ai_tests.rs"]
mod user_ai_tests;

#[cfg(test)]
#[path = "route_args_tests.rs"]
mod route_args_tests;

#[cfg(test)]
#[path = "cloud_plan_tests.rs"]
mod cloud_plan_tests;

#[cfg(test)]
#[path = "prompt_cloud_tests.rs"]
mod prompt_cloud_tests;

#[cfg(test)]
#[path = "prompt_provider_tests.rs"]
mod prompt_provider_tests;

#[cfg(feature = "databases")]
#[cfg(test)]
#[path = "prompt_warehouse_tests.rs"]
mod prompt_warehouse_tests;

pub const CONFIG_FILE: &str = "config.toml";
pub use saya_config::SPENDING_FILE;
pub const CONNECTIONS_FILE: &str = "connections.toml";
/// Existing files are read bounded; the same bound backs up and restores them.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

pub use commit::{commit, commit_expecting};
pub use draft::SetupDraft;
pub use plan::{PlannedWrite, SetupPlan, plan};
pub use recover::pending;

/// Everything the setup engine can fail with.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("{path}: {source}")]
    Io {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    #[error("refusing to follow the symlink {path}")]
    Symlink { path: std::path::PathBuf },
    #[error("{path} is larger than the {max} byte bound")]
    TooLarge { path: std::path::PathBuf, max: u64 },
    #[error("invalid setup input: {0}")]
    Draft(String),
    #[error("profile {0:?} already exists in connections.toml")]
    ProfileExists(String),
    #[error("existing file is unusable: {0}")]
    Existing(String),
    #[error("planned setup content is invalid: {0}")]
    InvalidResult(String),
    #[error("could not render setup content: {0}")]
    Render(String),
    #[error("setup could not be applied ({0}); the original files were restored")]
    ReloadFailed(String),
    #[error(
        "setup could not be applied ({message}); the automatic restore did NOT complete \
             ({restore}); `saya setup` will offer to restore the original files on the next run"
    )]
    ReloadRestoreFailed { message: String, restore: String },
    #[error(
        "restore did not complete: {}; the recovery marker and backups were kept; \
             fix the file and run `saya setup` again",
        .failures.join("; ")
    )]
    RestoreIncomplete { failures: Vec<String> },
    #[error("{file} changed since it was planned; plan again")]
    Stale { file: String },
    #[error("setup marker unusable: {0}")]
    Marker(String),
    #[error("an interrupted setup commit is pending in {path}; restore or finish it first")]
    CommitPending { path: std::path::PathBuf },
}
