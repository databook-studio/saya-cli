//! Without the `databases` feature there are no database slash commands: the
//! same seams `db.rs` states, empty. [`DbSlash`] has no value, so every
//! `SlashCommand::Db` arm in the shared layers is unreachable by construction.

use super::SlashParseError;
use super::catalog::{Category, CommandSpec};

/// No database slash command exists in this build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbSlash {}

/// No `/help` heading belongs only to a database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DbCategory {}

impl DbCategory {
    pub(crate) const fn heading(self) -> &'static str {
        match self {}
    }
}

pub(crate) const BEFORE_MODEL: &[Category] = &[];
pub(crate) const AFTER_MODEL: &[Category] = &[];
pub(crate) const AFTER_CONTINUE: &[CommandSpec] = &[];
pub(crate) const AFTER_MODE: &[CommandSpec] = &[];
pub(crate) const AFTER_RELOAD: &[CommandSpec] = &[];

/// `/start`'s usage line.
pub(crate) const START_USAGE: &str = "/start [--id <id>] <task> [--write path] [--tools name,...] [--plan] [--in-place] [--checkout] [--approve]";

/// `/help start`.
pub(crate) const START_HELP: &str = "start [--id <id>] <task> [--write path] [--tools name,...] [--plan] [--in-place] [--checkout] [--approve]\nStarts a bounded job in this session's workspace for long or background work; ordinary work is just a message. The task is the whole remaining text, with the flags above removed wherever they appear (put `--` before task text that begins with `--`). The id is generated unless `--id` states one, and the start names the id it chose. With no `--write`, the job may edit the whole workspace (`.`); an explicit `--write` narrows it. Each job needs fresh scope approval. A job runs in this folder, alongside the session; `--checkout` runs it in a separate checkout of the repository, which needs a Git working tree, and its changes reach the folder only when you apply them. Helpers work in the job's one managed working checkout, or in place over a plain folder with `--in-place`.";

/// No name is a database command.
pub(super) fn parse(
    _name: &str,
    _trimmed: &str,
    _arg: &str,
) -> Option<Result<Option<DbSlash>, SlashParseError>> {
    None
}

/// No database command has help.
pub(crate) fn command_help(_name: &str) -> Option<&'static str> {
    None
}

/// No database built-in is announced.
pub(crate) const ANNOUNCED: &[&str] = &[];

pub(crate) fn answered_here(command: &DbSlash) -> bool {
    match *command {}
}

impl DbSlash {
    pub(crate) fn tui_only(&self) -> Option<&'static str> {
        match *self {}
    }
}
