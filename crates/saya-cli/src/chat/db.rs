//! The database slash commands as chat operations: which fate each one has.

use super::ops::Op;
use super::ops_context::{ContextChange, ReadOp, SessionOp};
use crate::slash::db::DbSlash;

/// What a front hands the run to be told how each SQL query goes: the host's
/// hook for structured SQL events.
pub(crate) type SqlEvents = crate::agent::tools::SqlEventHook;

/// The context changes a database makes: the primary profile, a secondary one,
/// and removing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DbChange {
    /// `/connect <profile>` — the primary database.
    Connect,
    /// `/include <profile>` — a secondary database.
    Include,
    /// `/exclude <profile>` — remove one.
    Exclude,
}

/// The one operation a database command maps to.
pub(super) fn operation(command: &DbSlash) -> Op {
    let change =
        |change, profile: &String| Op::Rollover(ContextChange::Db(change), Some(profile.clone()));
    match command {
        DbSlash::Connect(profile) => change(DbChange::Connect, profile),
        DbSlash::Include(profile) => change(DbChange::Include, profile),
        DbSlash::Exclude(profile) => change(DbChange::Exclude, profile),
        DbSlash::Columns(_) => Op::Session(SessionOp::Db(command.clone())),
        other => Op::Read(ReadOp::Db(other.clone())),
    }
}
