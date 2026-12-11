pub(crate) mod coding;
mod config;
#[cfg(feature = "databases")]
pub(crate) mod connection;
#[cfg(feature = "databases")]
pub(crate) mod connection_schema;
#[cfg(feature = "databases")]
mod connection_schema_cache;
#[cfg(feature = "databases")]
mod contracts;
#[cfg(feature = "databases")]
mod investigation;
mod output;
pub(crate) mod package;
pub(crate) mod preferences;
mod query;
pub(crate) mod query_input;
#[cfg(feature = "databases")]
mod query_sql;
pub(crate) mod runtime;
// Recovery operations: the surface-neutral list/diff/restore over
// recorded edit checkpoints, plus the `/recovery` command layer the
// REPL, TUI and `--turn-file` all run through one `run_recovery`.
pub(crate) mod recovery;
pub(crate) mod run;
pub(crate) mod saved_sessions;
#[cfg(feature = "databases")]
mod state;

use crate::{cli::Command, config::runtime::RuntimeConfig, render::RenderFormat};
use saya_agent::ApprovalPolicy;
use saya_store::SqliteStateStore;

#[cfg(feature = "databases")]
// Re-exported `pub(crate)` so the agent contract tools load the cached schema
// the same way the CLI read commands do — one schema-lookup convention, not a
// second one that could disagree on "no cache" vs "empty cache". The write
// path (`remember`/`import`) keeps its own `cached_schema` (it resolves a
// fingerprint, not a classification); the read/classify paths use
// `cached_schema_availability` so a store error or undiscovered profile is
// `LiveSchemaUnavailable`, not a collapsed empty tree that would read `Stale`.
pub(crate) use contracts::cached_schema_availability;
#[cfg(feature = "databases")]
// Re-exported `pub(crate)` so the agent contract tools reuse the single
// identity-dropping `RetrievedContract → ContractView` mapping.
pub(crate) use contracts::contract_view;
#[cfg(feature = "databases")]
// Re-exported `pub(crate)` so the agent contract tools (2b-3a) reuse the single
// all-zero "no schema observed" fingerprint rather than inventing a second one.
pub(crate) use contracts::unobserved_fingerprint;
#[cfg(feature = "databases")]
pub use contracts::{run_contracts, run_contracts_request};
#[cfg(feature = "databases")]
pub use investigation::run_investigation;
#[cfg(feature = "databases")]
pub use investigation::{Replay, RunOutcome, run_investigation_outcome};
pub use output::{capture_output_start, capture_output_take, failure_message, result};
pub use run::run_management;

pub async fn run(
    command: Command,
    runtime: &RuntimeConfig,
    format: RenderFormat,
    approval: ApprovalPolicy,
    can_prompt: bool,
    included_profiles: Vec<String>,
) -> Result<i32, Box<dyn std::error::Error>> {
    let state = SqliteStateStore::new(crate::state_path::state_db_path());
    match command {
        // The retired `saya coding` spelling is answered in app::dispatch,
        // before the runtime loads; reaching here is a programming error.
        Command::Coding { .. } => unreachable!("handled in dispatch"),
        Command::Job {
            repository,
            program_dir,
            command,
            ..
        } => {
            coding::lane::run(
                command,
                repository,
                program_dir,
                runtime,
                format,
                &state,
                coding::Launch::Detached(approval),
            )
            .await
        }
        Command::Start(start) => {
            let (command, repository, program_dir) = start.into_parts();
            coding::cli::run(
                command,
                repository,
                program_dir,
                runtime,
                format,
                &state,
                coding::Launch::Detached(approval),
            )
            .await
        }
        Command::FollowUp(follow_up) => {
            let (command, repository, program_dir) = follow_up.into_parts();
            coding::cli::run(
                command,
                repository,
                program_dir,
                runtime,
                format,
                &state,
                coding::Launch::Detached(approval),
            )
            .await
        }
        Command::Config { command } => config::run(command, runtime, format),
        #[cfg(feature = "databases")]
        Command::Connection { command } => {
            connection::run(command, runtime, format, can_prompt, &state).await
        }
        Command::Sessions { command } => saved_sessions::run(command, format).await,
        Command::Preferences { command } => preferences::run(command, format, &state).await,
        Command::Ask { prompt, file } => {
            query::ask(
                prompt,
                file,
                runtime,
                format,
                approval,
                can_prompt,
                included_profiles,
                &state,
            )
            .await
        }
        #[cfg(feature = "databases")]
        Command::Query { sql, file } => {
            query_sql::run(sql, file, runtime, format, can_prompt, &state).await
        }
        #[cfg(feature = "databases")]
        Command::Contracts { command } => {
            contracts::run_contracts(command, runtime, format, &state).await
        }
        #[cfg(feature = "databases")]
        Command::Investigation { command } => {
            investigation::run_investigation(command, runtime, format, can_prompt, &state).await
        }
        // A fresh run is lowered onto a job in `app::dispatch`; what reaches
        // here is the read of a run that already exists.
        Command::Run {
            command: Some(command),
            ..
        } => run::run_command(command, runtime, format, &state).await,
        Command::Run { command: None, .. } => unreachable!("lowered in dispatch"),
        // Completions are handled in app::dispatch before the runtime loads;
        // reaching here is a programming error.
        Command::Completions { .. } => unreachable!("handled in dispatch"),
        #[cfg(feature = "databases")]
        // Demo is likewise handled in app::dispatch before the runtime loads.
        Command::Demo { .. } => unreachable!("handled in dispatch"),
        // Setup is likewise handled in app::dispatch before the runtime loads:
        // the guided flow runs without a resolved runtime and refuses before
        // reading stdin when there is no terminal.
        Command::Setup { .. } => unreachable!("handled in dispatch"),
        // MCP serve is likewise handled in app::dispatch before the runtime
        // loads: the server runs its own stdio loop with its own policy, and
        // the state store is not part of its surface.
        Command::Mcp { .. } => unreachable!("handled in dispatch"),
        // Runtime operators are dispatched before configuration or state is
        // opened; this match arm keeps the shared command router exhaustive.
        Command::Runtime { .. } => unreachable!("handled in dispatch"),
        // `saya package` is dispatched before configuration or state is opened.
        Command::Package { .. } => unreachable!("handled in dispatch"),
        // `saya update` is dispatched before configuration or state is opened.
        Command::Update { .. } => unreachable!("handled in dispatch"),
        // The editor protocol server is dispatched before configuration or state is opened.
        Command::Acp => unreachable!("handled in dispatch"),
    }
}

pub(crate) fn run_config_init(
    format: RenderFormat,
    project: bool,
) -> Result<i32, Box<dyn std::error::Error>> {
    config::run_init(format, project)
}

pub(crate) fn run_config_key(
    command: crate::cli::KeyCommand,
    format: RenderFormat,
) -> Result<i32, Box<dyn std::error::Error>> {
    config::run_key(command, format)
}
