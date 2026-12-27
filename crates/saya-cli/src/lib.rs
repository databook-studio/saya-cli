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
mod const_join;
#[cfg(feature = "databases")]
#[allow(dead_code)] // contract ops surface, not yet wired into an adapter
mod contracts;
mod data_hold;
mod data_replay;
#[cfg(feature = "databases")]
mod demo;
mod documents;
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
mod memory;
mod metrics_sink;
#[cfg(test)]
mod perf_guard;
#[allow(dead_code)] // the contract's first built-in plugin, not yet loaded by a run
mod plugins;
mod provider_words;
mod render;
pub mod render_run;
mod render_usage;
mod runtime_profile;
mod secret_input;
mod setup;
mod slash;
mod spending;
mod stream_render;
mod terminal_input;
#[cfg(test)]
mod test_support;
mod turn_ending;

#[cfg(test)]
mod privacy_tests;
mod profile_identity;
mod prompt_approval;
mod prompt_approval_metrics;
mod state_path;
mod update;
mod user_env;
#[cfg(test)]
mod user_env_tests;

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
pub use commands::db::{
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
#[cfg(feature = "databases")]
pub use slash::db::DbSlash;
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
    // The document reader is this program in another role. It is told apart before
    // anything is loaded: it has no configuration and no state.
    let mut arguments = std::env::args_os().skip(1);
    if arguments
        .next()
        .is_some_and(|a| a == documents::child::SUBCOMMAND)
    {
        return documents::child::run(arguments.next().is_some_and(|a| a == "--limits"));
    }
    let code = run(Cli::parse_from(std::env::args_os()));
    // A call that was cut as the program ended is still written down.
    spending::settle();
    code
}

#[cfg(all(test, unix))]
mod coding_test_support;

#[cfg(test)]
mod product_name_tests;
