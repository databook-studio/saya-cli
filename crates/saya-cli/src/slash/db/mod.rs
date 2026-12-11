//! The database slash commands, gated as one module: the one variant
//! [`DbSlash`] that `SlashCommand::Db` carries, the grammar of each command's
//! tail, and the catalogue rows and help text that name them. A build without
//! the `databases` feature compiles `db_none.rs` instead, which states the
//! same seams empty.

mod contracts;
mod export;
mod help;
mod investigation;
mod rows;

pub(crate) use contracts::ContractsRequest;
#[cfg(test)]
pub(crate) use export::ExportMode;
pub(crate) use export::MAX_REPORT_ROWS;
pub use export::{ExportFormat, ExportRequest};
pub(crate) use help::{START_HELP, command_help};
pub(crate) use rows::{
    AFTER_CONTINUE, AFTER_MODE, AFTER_MODEL, AFTER_RELOAD, BEFORE_MODEL, DbCategory, START_USAGE,
};

use super::SlashParseError;
use crate::cli::InvestigationCommand;

/// A slash command that needs a database: the profile commands, the query
/// commands, the contract store and the saved investigations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbSlash {
    Connect(String),
    Connections,
    Include(String),
    Exclude(String),
    Schema(bool),
    Sql(String),
    /// `/export [--snapshot|--refresh] [--overwrite] [--rows N]
    /// [--format csv|json|md] <path>` — what to write and where, parsed once
    /// here so every adapter sees the same request. No mode flag is the
    /// legacy refresh. The extension or `--format` selects the file: `.md`
    /// (or `--format md`) writes today's Markdown report, `.csv`/`.json` the
    /// data file. `/report <args>` is this command's one-release alias, so it
    /// produces **this** variant with [`ExportRequest::via_report_alias`]
    /// set: one operation, one writer, two spellings.
    Export(ExportRequest),
    Chart(String),
    Explain(String),
    /// Choose which columns wide result tables show in the TUI:
    /// `/columns name1,name2` filters; `/columns` or `/columns all` resets.
    Columns(Option<String>),
    /// A contract slash command (`/contracts <verb>`, `/remember`, `/forget`,
    /// and the one-release spellings `/contract`, `/queue`, `/confirm`,
    /// `/reject`, `/approve-all`), already translated to the same
    /// `ContractsCommand` the headless `saya contracts` parser produces, plus
    /// the deprecation note a deprecated spelling states. The adapter hands it
    /// to the shared `run_contracts_request` dispatcher — no second parsing.
    Contracts(ContractsRequest),
    /// A saved-investigation slash command (`/investigation …`, and
    /// `/investigations` as `list`), already translated to the same
    /// `InvestigationCommand` the headless `saya investigation` parser
    /// produces. Both the headless REPL and the TUI hand it to the shared
    /// `run_investigation` operation — no second parsing, store, or
    /// rendering; only the TUI's save-without-SQL fill is adapter-specific.
    Investigation(InvestigationCommand),
}

/// Parses `/<name> <arg>` when `name` is a database command. `None` means the
/// name is not one of them; `Some(Ok(None))` is a contract spelling that
/// states no command. `trimmed` is the whole line, whose tails some grammars
/// keep verbatim.
pub(super) fn parse(
    name: &str,
    trimmed: &str,
    arg: &str,
) -> Option<Result<Option<DbSlash>, SlashParseError>> {
    let required = || {
        (!arg.is_empty())
            .then(|| arg.to_owned())
            .ok_or_else(|| SlashParseError("command requires an argument".into()))
    };
    let tail_of = |word: &str| trimmed.strip_prefix(word).unwrap_or("");
    let command = match name {
        "connect" => required().map(DbSlash::Connect),
        "connections" => Ok(DbSlash::Connections),
        "include" => required().map(DbSlash::Include),
        "exclude" => required().map(DbSlash::Exclude),
        "schema" => Ok(DbSlash::Schema(arg == "refresh")),
        "sql" => {
            let query = tail_of("/sql").trim();
            if query.is_empty() {
                Err(SlashParseError("sql requires a query".into()))
            } else {
                Ok(DbSlash::Sql(query.to_string()))
            }
        }
        "export" => export::parse_export(tail_of("/export").trim_start()).map(DbSlash::Export),
        // `/report` is `/export --format md`'s one-release alias, not a
        // second command: one variant, one writer, one document.
        "report" => export::parse_report(tail_of("/report").trim_start()).map(DbSlash::Export),
        "chart" => Ok(DbSlash::Chart(arg.trim().to_string())),
        "explain" => Ok(DbSlash::Explain(arg.trim().to_string())),
        "columns" => Ok(DbSlash::Columns((!arg.is_empty()).then(|| arg.to_owned()))),
        "contracts" | "contract" | "remember" | "forget" | "queue" | "confirm" | "reject"
        | "approve-all" => {
            // The contract slash adapters: translate to the same
            // `ContractsCommand` the headless parser produces and hand it to
            // the shared dispatcher. `confirm`/`reject` translate to
            // `ContractsCommand::Decide`.
            return Some(
                contracts::parse_contract_command(name, arg)
                    .map(|maybe| maybe.map(DbSlash::Contracts)),
            );
        }
        "investigation" | "investigations" => {
            // The saved-investigation slash adapter: the tail is verbatim — a
            // flag value runs to the next known flag, so SQL keeps its
            // interior whitespace. `/investigations` is `list`.
            let tail = trimmed
                .strip_prefix(&format!("/{name}"))
                .unwrap_or("")
                .trim_start();
            return Some(
                investigation::parse_investigation_command(name, tail)
                    .map(|command| Some(DbSlash::Investigation(command))),
            );
        }
        _ => return None,
    };
    Some(command.map(Some))
}

/// The database built-ins an ACP session announces, after `skills`.
pub(crate) const ANNOUNCED: &[&str] = &["connections"];

/// Whether an ACP session answers this command in words, as the line does.
pub(crate) fn answered_here(command: &DbSlash) -> bool {
    matches!(command, DbSlash::Connections)
}

impl DbSlash {
    /// The word of a command the headless session refuses because only the
    /// full-screen terminal runs it.
    pub(crate) fn tui_only(&self) -> Option<&'static str> {
        match self {
            Self::Export(_) => Some("export"),
            Self::Chart(_) => Some("chart"),
            Self::Explain(_) => Some("explain"),
            _ => None,
        }
    }
}
