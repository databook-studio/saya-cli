// The database-only items of a module, stated once as a block instead of one
// cfg each. `databases! { .. }` is compiled with the `databases` feature,
// `no_databases! { .. }` without it. Defined before any `mod` so every module
// sees them.
macro_rules! databases {
    ($($item:item)*) => { $( #[cfg(feature = "databases")] $item )* };
}
macro_rules! no_databases {
    ($($item:item)*) => { $( #[cfg(not(feature = "databases"))] $item )* };
}

mod agent;
mod always_allow;
mod answering_receipts;
mod app;
mod approval_facts;
mod budget_wording;
mod change_diff;
#[cfg(feature = "databases")]
mod chart;
#[allow(dead_code)] // contract types only: the session, turn and front consume them
mod chat;
mod cli;
mod commands;
mod config;
mod connection;
#[cfg(feature = "databases")]
#[allow(dead_code)] // contract ops surface, not yet wired into an adapter
mod contracts;
#[cfg(feature = "databases")]
mod demo;
#[allow(dead_code)] // theme + view model land before the screens that read them
mod front;
mod grant_token;
#[cfg(test)]
mod host_h3_red_tests;
#[cfg(test)]
mod host_parity_tests;
#[cfg(test)]
mod host_red_tests;
mod interactive;
mod local_metrics;
mod local_metrics_format;
#[cfg(test)]
mod local_metrics_format_tests;
mod local_metrics_index;
#[cfg(test)]
mod local_metrics_tests;
mod local_models;
mod mcp;
mod metrics_sink;
#[cfg(test)]
mod perf_guard;
#[allow(dead_code)] // the contract's first built-in plugin, not yet loaded by a run
mod plugins;
mod render;
pub mod render_run;
mod render_usage;
mod runtime_profile;
mod secret_input;
mod setup;
mod slash;
mod stream_render;
mod terminal_input;
#[cfg(test)]
mod test_support;

#[cfg(test)]
mod privacy_tests;
mod profile_identity;
mod prompt_approval;
mod prompt_approval_metrics;
mod state_path;
mod update;

use clap::Parser;

pub use app::run;
#[cfg(feature = "databases")]
pub use cli::{
    ClaimKindArg, ConnectionCommand, ContractsCommand, ForgetReasonArg, InvestigationCommand,
    ReviewDecisionArg,
};
pub use cli::{
    Cli, CodingCommand, Command, ConfigCommand, FormatArg, GlobalOptions, PrintOptions, RootMode,
    RunCommand, ThemeArg,
};
pub use commands::coding::{
    ChildFollowUpRequest, ChildFollowUpStarted, CodingApplication, CodingApprovalRequest,
    CodingAuthorization, CodingError, CodingJobRequest, CodingReview, CodingTask, LaunchPlan,
    NativeCodingJob, OneShotMode, OneShotRequest, OneShotResult, dispatch_coding, launch_plan,
    oneshot_finish, oneshot_start, resolve_mode,
};
#[cfg(feature = "databases")]
pub use commands::{
    Replay, RunOutcome, run_contracts, run_contracts_request, run_investigation,
    run_investigation_outcome,
};
pub use commands::{capture_output_start, capture_output_take, run_management};
pub use config::runtime::{RuntimeConfig, approval_name, load_with_sources};
// The `TerminalEvent::DoctorTask` payload types: a public enum may not
// expose crate-only types, so they ride the same public re-export the
// contract views do.
pub use config::doctor_task::{CheckStatus, TaskCheck};

pub use interactive::session::lifecycle::paths::{default_session_dir, resolve_session_dir};
pub use interactive::{Session, SessionAction, SessionState};
pub use profile_identity::profile_identity;
pub use render::{
    ContractClaimView, ContractConflictView, ContractQueueItemView, ContractView, RenderFormat,
    TerminalEvent, render_event,
};
// The run event renderer's public seam: the equivalence test renders `RunEvent`
// lines with it, and `run_management` is the one dispatcher the slash
// adapters and the headless `saya run` commands share.
pub use render_run::render_run_event;
pub use slash::{SessionsRequest, SlashCommand, parse_slash_command};
// The documented view of the slash catalogue: `docs/reference/slash-commands.md`'s command
// table is rendered from it by `tests/docs_claims/command_table.rs`, so the
// page and `/help` are one table and drift fails the suite.
pub use slash::catalog::{DocumentedCommand, documented_commands};
pub use state_path::resolve_state_db_path;

pub fn run_from_env() -> i32 {
    // Before argument parsing: the lifecycle timeline's pre-model span starts
    // at process start, not at the first coding command.
    commands::coding::lifecycle::mark_process_start();
    run(Cli::parse_from(std::env::args_os()))
}

#[cfg(all(test, unix))]
mod coding_test_support;
