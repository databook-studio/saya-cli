//! The slash commands the surface answers itself (`03` §4.1): `/sql`,
//! `/export`, `/chart` and `/investigation` — and, since the harness run engine
//! is not this surface's (O5, K8), one pointer line for `/run …`, `/run cancel
//! …` and `/runs`.
//!
//! Two halves, both pure. [`read`] reads one submitted line through the
//! crate's one slash parser and answers what the line comes to: a [`Cmd`] the
//! runtime performs, a sentence the surface says instead, or nothing at all —
//! the line is a turn's. [`land`] files what a command handed back into the
//! transcript: a query's rows as a result entry (`02` §3.3, T6's preview and
//! table), a command's own sentence as a notice (`02` §3.10), a failure as the
//! error block (`02` §3.7). Nothing here runs a query, writes a file or paints
//! a row.
//!
//! What the commands do lives beside this file: [`super::direct_run`] performs
//! them off the loop's thread — `/sql` through today's bounded, read-only
//! worker — and [`super::direct_trust`] holds the workspace trust answer.

use super::direct_db as db;
pub(crate) use super::direct_db::Direct;
use super::model::Model;
use super::msg::Cmd;
use crate::commands::recovery::RecoveryCommand;
#[cfg(feature = "databases")]
use crate::front::view::ResultPreview;
use crate::front::view::{Entry, Error, Notice};
use crate::slash::catalog::{Surface, runs_on};
use crate::slash::{SlashCommand, parse_slash_command_where};

/// What the surface says to `/run …`, `/run cancel …` and `/runs` (O5): the
/// harness run engine is not this surface's, and the pointer names the terminal
/// command that drives it. The line REPL keeps today's behavior.
pub(crate) const RUN_MOVED: &str = "/run moved out of chat — use `saya run` in a terminal";

/// What a direct command handed back.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DirectOutcome {
    #[cfg(feature = "databases")]
    /// The rows a query returned: a result entry (`02` §3.3).
    Result(ResultPreview),
    /// One line the surface says in the transcript, in its own voice
    /// (`02` §3.10).
    Notice(String),
    /// What ended a direct command in failure (`02` §3.7).
    Error(String),
    /// A command the operator typed with `!`: the step a model `shell` call
    /// would draw, for the command and what it printed.
    Shell(crate::chat::bang::Ran),
}

/// What one submitted line comes to.
pub(crate) enum Read {
    /// Not the surface's own command: a turn's line.
    Turn,
    /// One command the runtime performs.
    Cmd(Cmd),
    /// The words the line is answered with instead of running.
    Said(String),
    /// Open the changes pane on the last turn (`/diff turn`).
    Changes,
}

/// Reads one submitted line as a direct command, or leaves it to a turn.
pub(crate) fn read(model: &Model, line: &str) -> Read {
    match parse_slash_command_where(line, |name| runs_on(name, Surface::Tui)) {
        Ok(Some(SlashCommand::Db(command))) => db::read(model, command),
        // `/diff turn` is the pane's own view of the transcript; `/diff` is the
        // session's operation, which the chat layer's table reads.
        Ok(Some(SlashCommand::Recovery(RecoveryCommand::TurnDiff))) => {
            if model.has_changes() {
                Read::Changes
            } else {
                Read::Said(super::view::changes::NOTHING.to_owned())
            }
        }
        // O5: the harness run engine is not this surface's, so every spelling
        // of it — `/run …`, `/run cancel …`, `/runs` — is one pointer line to
        // the terminal command that does drive it. A hidden command elsewhere
        // still resolves and runs: the hide is the catalogue's, not this
        // match's.
        Ok(Some(SlashCommand::Run(_) | SlashCommand::RunCancel(_) | SlashCommand::Runs(_))) => {
            Read::Said(RUN_MOVED.to_owned())
        }
        // Every other line — a message, and a command whose argument is a
        // later unit's — is still a turn's (T18's rule for `/mode plan`).
        Ok(_) => Read::Turn,
        // A malformed command is the surface's own answer: it says what the
        // parser said rather than sending the line to the model.
        Err(error) => Read::Said(error.to_string()),
    }
}

/// Files what a direct command handed back at its place in the newest turn.
pub(crate) fn land(model: &mut Model, outcome: DirectOutcome) {
    let entry = match outcome {
        DirectOutcome::Shell(ran) => Entry::Activity(super::direct_shell::block(&ran)),
        #[cfg(feature = "databases")]
        DirectOutcome::Result(preview) => Entry::ResultPreview(preview),
        DirectOutcome::Notice(message) => Entry::Notice(Notice { message }),
        DirectOutcome::Error(message) => Entry::Error(Error {
            message,
            kept: false,
        }),
    };
    model.transcript.current().push(entry);
}
