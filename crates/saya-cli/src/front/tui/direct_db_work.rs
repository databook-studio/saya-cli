//! The database reads and writes the command table performs off the loop's
//! thread: `/schema`, `/explain`, `/sql`, `/contracts`, `/investigation`, and
//! the one line `/connections` answers.

use crate::config::runtime::RuntimeConfig;
use crate::front::tui::direct_db::{NOTHING_TO_CHART, NOTHING_TO_EXPORT};
use crate::front::tui::ops::{Asked, OpsDeps};
use crate::front::tui::ops_work::Work;
use crate::front::tui::ops_work_io::captured;
use crate::slash::db::{ContractsRequest, DbSlash};

/// What `/connections` says with no profile configured, in today's words.
pub(crate) const NO_PROFILES: &str = "No configured connection profiles. Add one to \
     .saya/connections.toml (see `saya config init`) or pass --connections.";

/// What `/explain` says with no statement to explain.
const EXPLAIN_NEEDS_A_STATEMENT: &str =
    "`/explain` needs a statement: `/explain <sql>` explains the one you name";

/// One shared database operation the port performs off the loop's thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DbWork {
    /// `/schema [refresh]` — the schema view, or a refresh of it.
    Schema { refresh: bool },
    /// `/explain [sql]` — the statement's plan.
    Explain(String),
    /// `/contracts …` — the knowledge store's one operation.
    Contracts(ContractsRequest),
    /// `/sql <query>` — one bounded read-only statement.
    Sql(String),
    /// `/investigation …` — saved investigations.
    Investigation(crate::cli::InvestigationCommand),
}

/// The work a database read states, or the words that answer it directly.
pub(crate) fn read(deps: &OpsDeps, command: DbSlash) -> Asked {
    let work = |work| Asked::Work(Work::Db(work));
    match command {
        // A read of the configuration in force, so the answer follows a reload
        // instead of repeating what the launch resolved.
        DbSlash::Connections => Asked::Notice(connections_words(&deps.runtime.current())),
        DbSlash::Schema(refresh) => work(DbWork::Schema { refresh }),
        DbSlash::Explain(sql) => work(DbWork::Explain(sql)),
        DbSlash::Contracts(request) => work(DbWork::Contracts(request)),
        DbSlash::Sql(sql) => work(DbWork::Sql(sql)),
        DbSlash::Investigation(request) => work(DbWork::Investigation(request)),
        // The direct reader holds the surface's last result and claims these
        // two before this table; with none in hand there is nothing to write
        // or to chart, which is exactly what the surface says.
        DbSlash::Export(_) => Asked::Notice(NOTHING_TO_EXPORT.to_owned()),
        DbSlash::Chart(_) => Asked::Notice(NOTHING_TO_CHART.to_owned()),
        other => Asked::Error(format!(
            "this surface cannot perform that session command ({other:?})"
        )),
    }
}

/// Performs one database operation and answers with the words it produced.
pub(crate) fn perform_work(deps: &OpsDeps, work: DbWork) -> Asked {
    match work {
        DbWork::Contracts(request) => {
            let runtime = deps.runtime.current();
            captured(
                crate::commands::db::run_contracts_request(
                    request,
                    &runtime,
                    deps.format,
                    &deps.state_db,
                ),
                |code| code == 0,
            )
        }
        DbWork::Schema { refresh } => {
            let runtime = deps.runtime.current();
            let profile = deps.state().profile.clone();
            captured(
                crate::interactive::session_schema::run(
                    &runtime,
                    profile.as_deref(),
                    refresh,
                    false,
                    deps.format,
                    &deps.state_db,
                ),
                |completed| completed,
            )
        }
        DbWork::Sql(sql) => statement(deps, sql),
        DbWork::Explain(sql) => {
            if sql.trim().is_empty() {
                return Asked::Notice(EXPLAIN_NEEDS_A_STATEMENT.to_owned());
            }
            statement(deps, format!("EXPLAIN {sql}"))
        }
        DbWork::Investigation(command) => {
            let runtime = deps.runtime.current();
            captured(
                crate::commands::db::run_investigation(
                    command,
                    &runtime,
                    deps.format,
                    false,
                    &deps.state_db,
                ),
                |code| code == 0,
            )
        }
    }
}

/// One bounded, read-only statement through the shared session path, with what
/// it printed as the entry.
fn statement(deps: &OpsDeps, sql: String) -> Asked {
    let runtime = deps.runtime.current();
    let profile = deps.state().profile.clone();
    captured(
        crate::interactive::session_sql::run(
            &runtime,
            profile.as_deref(),
            &sql,
            false,
            deps.format,
        ),
        |_| true,
    )
}

/// The profile list `/connections` names, in today's wording: the one the
/// configuration in force holds, which is what a reload just moved.
fn connections_words(runtime: &RuntimeConfig) -> String {
    let names: Vec<&str> = runtime
        .connections
        .profiles
        .keys()
        .map(String::as_str)
        .collect();
    if names.is_empty() {
        return NO_PROFILES.to_owned();
    }
    format!("Profiles: {}", names.join(", "))
}
