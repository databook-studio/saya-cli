//! `saya preferences` and `/preferences`: the person's own list, add, edit and
//! forget over the choices in `MEMORY.md` — no database profile needed, and
//! clearly separate from `/remember`/`/forget`/`contracts` (database
//! knowledge).

pub(crate) mod operations;
pub(crate) mod render;
pub(crate) mod session;
pub(crate) use session::run_in_session;
#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;

use crate::cli::PreferencesCommand;
use crate::commands::output::{failure_message, result};
use crate::interactive::session_workspace::resolve_root;
use crate::render::RenderFormat;
use saya_store::{MemoryFile, MemoryItem, SqliteStateStore};
use std::path::{Path, PathBuf};

/// The typed outcome of one operation, rendered by [`render::render`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PreferenceOutcome {
    Added(MemoryItem),
    Listed {
        file: PathBuf,
        root: Option<PathBuf>,
        items: Vec<MemoryItem>,
    },
    Edited(MemoryItem),
    Forgotten {
        existed: bool,
        id: String,
    },
    ForgottenAll(usize),
    Refused(PreferenceRefusal),
}

/// Why an operation refused. Every variant is a one-sentence remedy in the
/// renderer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PreferenceRefusal {
    NoWorktree,
    TextNotAccepted,
    TooMany,
    TooMuchText,
    NotFound,
    InvalidId,
    /// The file could not be read or written; it was left as it was.
    Unavailable(String),
}

/// Runs one preferences subcommand. The project is the launch directory's, as
/// a session would bind it. Never prompts and never reads stdin.
pub(crate) async fn run(
    command: PreferencesCommand,
    format: RenderFormat,
    state: &SqliteStateStore,
) -> Result<i32, Box<dyn std::error::Error>> {
    let root = std::env::current_dir()
        .ok()
        .and_then(|cwd| resolve_root(None, &cwd).ok().flatten());
    let outcome = execute(command, root.as_deref(), state).await;
    let (code, message) = render::render(&outcome);
    if code == 0 {
        result(message, format)
    } else {
        failure_message(code, message, format)
    }
}

/// The one command-to-operation mapping every surface shares.
pub(crate) async fn execute(
    command: PreferencesCommand,
    root: Option<&Path>,
    state: &SqliteStateStore,
) -> PreferenceOutcome {
    if let Some(root) = root {
        crate::memory::adopt(state, root).await;
    }
    let root = root.map(Path::to_path_buf);
    let done = crate::memory::off_thread(state, move |file| {
        let root = root.as_deref();
        Ok(apply(command, &file, root))
    });
    done.await.unwrap_or_else(|error| {
        PreferenceOutcome::Refused(PreferenceRefusal::Unavailable(error.to_string()))
    })
}

fn apply(command: PreferencesCommand, file: &MemoryFile, root: Option<&Path>) -> PreferenceOutcome {
    match command {
        PreferencesCommand::List { everywhere } => operations::list(file, root, everywhere),
        PreferencesCommand::Add { text, everywhere } => {
            operations::add(file, root, &text, everywhere)
        }
        PreferencesCommand::Edit { id, text } => operations::edit(file, root, &id, &text),
        PreferencesCommand::Forget { id } => operations::forget(file, root, &id),
        PreferencesCommand::ForgetAll => operations::forget_all(file, root),
    }
}
