//! The database commands of the full-screen surface: `/sql`, `/export`,
//! `/chart` and `/investigation` as direct commands the surface answers
//! itself, and the shared reads and writes (`/schema`, `/explain`,
//! `/contracts`, `/connections`) its command table performs. A build without
//! the `databases` feature compiles `direct_db_none.rs`, where each of these
//! types has no value.

use std::sync::Arc;

use saya_types::{ExecutionEvidence, QueryResult};

use super::direct::Read;
use super::model::Model;
use super::msg::Cmd;
use crate::front::view::{Entry, ResultPreview};
use crate::interactive::tui::LastQuery;
use crate::slash::db::{DbSlash, ExportRequest};

#[path = "direct_chart_args.rs"]
pub(crate) mod chart_args;
#[path = "direct_export.rs"]
pub(crate) mod export;
#[path = "direct_save.rs"]
pub(crate) mod save;
#[path = "direct_sql.rs"]
pub(crate) mod sql;
#[path = "direct_db_work.rs"]
mod work;

pub(crate) use sql::perform;
pub(crate) use work::{DbWork, perform_work, read as read_op};

/// What `/export` says with no result to write (`03` §4.1).
pub(crate) const NOTHING_TO_EXPORT: &str = "Nothing to export yet — run a query first.";

/// What `/chart` says with no result to chart, in today's words.
pub(crate) const NOTHING_TO_CHART: &str = "Nothing to chart yet — run a query first.";

/// One command the surface reads as its own, already resolved against the
/// state the surface holds: the run's connection, and the result to write.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Direct {
    /// `/sql <query>`: run the query through today's bounded read-only worker,
    /// on the connection the run is on.
    Sql {
        profile: Option<String>,
        sql: String,
    },
    /// `/export <path>`: write this result through today's export — the
    /// Markdown report when the request names one, the data writer otherwise.
    Export {
        /// The one parsed `/export` request: the format the destination's
        /// extension or `--format` names, its `--rows` bound, and whether an
        /// existing file may be replaced.
        request: ExportRequest,
        result: QueryResult,
        /// The execution's provenance: what the report states, and what the
        /// line REPL's own report reads from its capture.
        evidence: Option<Arc<ExecutionEvidence>>,
    },
    /// `/chart [kind] [path]`: chart this result through today's renderer.
    Chart { args: String, result: QueryResult },
    /// `/investigation …`: the crate's own parsed command, and the query a
    /// `save` with no `--sql` is filled from.
    Investigation {
        command: crate::cli::InvestigationCommand,
        last_query: Option<LastQuery>,
    },
}

/// Reads a database command as one the surface answers itself, or leaves the
/// line to a turn.
pub(super) fn read(model: &Model, command: DbSlash) -> Read {
    match command {
        DbSlash::Sql(sql) => Read::Cmd(Cmd::Direct(Direct::Sql {
            profile: model.database_name().map(str::to_owned),
            sql,
        })),
        DbSlash::Export(request) => match target(model) {
            Some((result, evidence)) => Read::Cmd(Cmd::Direct(Direct::Export {
                request,
                result,
                evidence,
            })),
            None => Read::Said(no_result(model)),
        },
        DbSlash::Chart(args) => match target(model) {
            Some((result, _)) => Read::Cmd(Cmd::Direct(Direct::Chart { args, result })),
            None => Read::Said(NOTHING_TO_CHART.to_owned()),
        },
        DbSlash::Investigation(command) => Read::Cmd(Cmd::Direct(Direct::Investigation {
            command,
            last_query: last_query(model),
        })),
        _ => Read::Turn,
    }
}

/// The result `/export` and `/chart` write: the one the cursor holds (T15)
/// when it holds a result, else the newest result the conversation shows —
/// with the execution's provenance, when it has one.
fn target(model: &Model) -> Option<(QueryResult, Option<Arc<ExecutionEvidence>>)> {
    let preview = shown(model)?
        .into_iter()
        .find(|preview| preview.refusal.is_none())?;
    Some((preview.result.clone(), preview.evidence.clone()))
}

/// What `/export` says with no held result: the newest capture's refusal in
/// its own words when the surface holds one, else that there is nothing yet.
fn no_result(model: &Model) -> String {
    let refused = shown(model).and_then(|previews| previews.into_iter().find_map(|p| p.refusal));
    match refused {
        Some(reason) => format!(
            "Nothing to export: {}.",
            crate::front::tui::view::refusal_words(reason)
        ),
        None => NOTHING_TO_EXPORT.to_owned(),
    }
}

/// The results the surface shows, the focused one first and then the
/// conversation's newest first — the order `/export` and `/chart` read.
fn shown(model: &Model) -> Option<Vec<&ResultPreview>> {
    let mut previews = Vec::new();
    if let Some(Entry::ResultPreview(preview)) = model.focused_entry() {
        previews.push(preview);
    }
    let newest = model
        .turns()
        .iter()
        .rev()
        .flat_map(|turn| turn.entries().iter().rev())
        .filter_map(|entry| match entry {
            Entry::ResultPreview(preview) => Some(preview),
            _ => None,
        });
    previews.extend(newest);
    (!previews.is_empty()).then_some(previews)
}

/// The last query the conversation shows, as today's `/investigation save`
/// fill reads it: the SQL it ran and the connection that ran it.
fn last_query(model: &Model) -> Option<LastQuery> {
    model
        .turns()
        .iter()
        .rev()
        .flat_map(|turn| turn.entries().iter().rev())
        .find_map(|entry| match entry {
            Entry::ResultPreview(preview) if preview.refusal.is_none() => Some(LastQuery {
                sql: preview.sql.clone(),
                connection: Some(preview.connection.clone()),
            }),
            _ => None,
        })
}
