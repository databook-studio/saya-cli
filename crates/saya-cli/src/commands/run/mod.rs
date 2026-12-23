//! `saya run`: one concept, jobs.
//!
//! A fresh `saya run "<goal>" --allow <scopes>` is lowered onto the job start
//! `saya start` takes ([`as_job`]); nothing here drives a run, and no run
//! directory is created. What remains of the old run surface is read-only:
//! `list`, `show` and `log` over runs that already exist on disk. `resume` and
//! `cancel` refuse, because only the run engine could continue or change a
//! run and it is gone; the refusal says how to start the same goal as a job.

pub(crate) mod as_job;
#[cfg(test)]
mod as_job_tests;
mod files;
mod reads;
// The `--allow` grammar is crate-reachable because the session approval's
// grant token suggester feeds its tokens back through this parser — the
// parser is the grammar's single authority, never duplicated.
pub(crate) mod scopes;

use crate::config::runtime::RuntimeConfig;
use crate::render::RenderFormat;
use saya_store::SqliteStateStore;
use saya_types::{PauseReason, RunEvent, RunId};
use std::path::PathBuf;

/// The line a read of an old run is answered with on stderr.
const OLD_RUN_NOTE: &str = "saya run list, show and log read runs made before saya run started \
     jobs; new work is a job: see saya job list";

/// What `resume` and `cancel` say. One line: old runs can be read, not
/// continued, and the goal starts again as a job.
const OLD_RUN_REFUSAL: &str = "old runs can be read but not resumed or cancelled: read the goal \
     with `saya run show <id>`, then start it as a job with `saya run \"<goal>\" --allow <scopes>`";

/// The old-run reads a command line asks for, answering with a one-line
/// deprecation note on stderr.
pub(super) async fn run_command(
    command: crate::cli::RunCommand,
    runtime: &RuntimeConfig,
    format: RenderFormat,
    state: &SqliteStateStore,
) -> Result<i32, Box<dyn std::error::Error>> {
    if matches!(
        command,
        crate::cli::RunCommand::List
            | crate::cli::RunCommand::Show { .. }
            | crate::cli::RunCommand::Log { .. }
    ) {
        eprintln!("{OLD_RUN_NOTE}");
    }
    run_management(command, runtime, format, state).await
}

/// The management surface the slash adapters share with `saya run`: one
/// dispatcher onto the same `reads` paths, so `/runs <id>` and
/// `saya run show <id>` cannot drift — they are the same call. A management
/// read starts nothing.
pub async fn run_management(
    command: crate::cli::RunCommand,
    runtime: &RuntimeConfig,
    format: RenderFormat,
    state: &SqliteStateStore,
) -> Result<i32, Box<dyn std::error::Error>> {
    match command {
        crate::cli::RunCommand::List => reads::list(runtime, format, state).await,
        crate::cli::RunCommand::Show { run_id } => {
            reads::show(&run_id, runtime, format, state).await
        }
        crate::cli::RunCommand::Log { run_id } => reads::log(&run_id, runtime, format, state).await,
        crate::cli::RunCommand::Resume { .. } | crate::cli::RunCommand::Cancel { .. } => {
            crate::commands::output::failure_message(2, OLD_RUN_REFUSAL.to_owned(), format)
        }
    }
}

/// The runs root: `SAYA_RUNS_DIR` when set, the platform data home otherwise.
/// Resolved at call time, like every path the run surface touches.
pub(crate) fn runs_dir() -> PathBuf {
    #[cfg(not(test))]
    return saya_harness::paths::default_runs_dir();
    // The harness reads the environment itself, which a test build must not.
    #[cfg(test)]
    {
        let var = |name| crate::user_env::var_os(name).and_then(|value| value.into_string().ok());
        saya_harness::paths::resolve_runs_dir(
            var(saya_harness::paths::RUNS_DIR_ENV).as_deref(),
            var("XDG_DATA_HOME").as_deref(),
            var("APPDATA").as_deref(),
            var("HOME").as_deref(),
        )
    }
}

/// Parses a run-id argument. A malformed id is a usage error, so an untrusted
/// string never becomes a path component.
pub(super) fn parse_run_id(raw: &str) -> Result<RunId, String> {
    RunId::parse(raw)
        .map_err(|_| "run id must be non-empty and use only letters, digits, '-', '_'".to_string())
}

/// The pause reason the journal last recorded, for messages that name it.
pub(super) fn last_pause(journal: &saya_harness::journal::Journal) -> Option<PauseReason> {
    match journal.rebuild() {
        Ok(state) => match state.last {
            Some(RunEvent::Paused { reason }) => Some(reason),
            _ => None,
        },
        Err(_) => None,
    }
}
