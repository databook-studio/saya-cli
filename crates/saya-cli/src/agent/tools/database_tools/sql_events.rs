//! Structured SQL events: what a host that asked for them is told about each
//! `bounded_sql_query` — that it started, and how it ended — as typed data, not
//! as the text the model reads.
//!
//! `DatabaseTools` carries an optional [`SqlEventHook`]. With none (every
//! surface but a host that opted in) nothing is built and nothing is sent. The
//! events describe the call, not the model's view of it: the typed result
//! arrives whole as the connector capped it, even when the model's own copy was
//! cut or redacted, because the host is the user's own application showing the
//! user's own query. The data-sharing gate is not bypassed: a call it refuses
//! never touches a database, so there is nothing to show but the refusal.

use std::sync::Arc;
use std::time::Instant;

use futures_util::future::BoxFuture;
use saya_agent::ToolError;
use saya_types::QueryResult;

use super::super::DatabaseTools;
use crate::agent::db::state_tools::ExecutedQuery;

/// The one tool that emits events: a single connection, rows returned.
pub(crate) const SQL_EVENT_TOOL: &str = "bounded_sql_query";

/// What the connectors' safety layer says first when it refuses a statement.
const SAFETY_REFUSAL: &str = "rejected by read-only safety policy";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SqlStatus {
    Running,
    Ok,
    Error,
    Refused,
    Cancelled,
}

/// One event of one query. `result` is the connector's typed result, only on
/// [`SqlStatus::Ok`]; `error` is the sanitized reason, on the others that end.
#[derive(Debug)]
pub(crate) struct SqlEvent {
    pub(crate) tool: &'static str,
    pub(crate) connection: String,
    pub(crate) sql: String,
    pub(crate) status: SqlStatus,
    pub(crate) result: Option<QueryResult>,
    pub(crate) elapsed_ms: u64,
    pub(crate) error: Option<String>,
}

/// The host's side: awaited by the tool, so an event is sent before the call
/// goes on and the host sees them in order.
pub(crate) type SqlEventHook = Arc<dyn Fn(SqlEvent) -> BoxFuture<'static, ()> + Send + Sync>;

/// A query in flight: who is told about it, and since when.
pub(super) struct SqlRun {
    hook: Option<(SqlEventHook, String, String)>,
    started: Instant,
}

impl DatabaseTools {
    /// Installs the host's hook on a toolset that is already shared, the way
    /// the capture hook is.
    pub(crate) fn set_sql_events(&self, hook: SqlEventHook) {
        let mut slot = match self.sql.sql_events.lock() {
            Ok(slot) => slot,
            Err(poisoned) => poisoned.into_inner(),
        };
        *slot = Some(hook);
    }

    fn sql_hook(&self) -> Option<SqlEventHook> {
        match self.sql.sql_events.lock() {
            Ok(slot) => slot.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// The connection a call runs on: the name the model wrote, or the primary
    /// when it omitted one — never the omission.
    pub(super) fn connection_name(&self, arguments: &serde_json::Value) -> String {
        arguments
            .get("connection")
            .and_then(serde_json::Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| self.sql.registry.primary_name().to_owned())
    }

    /// Tells the host the query started.
    pub(super) async fn sql_started(&self, arguments: &serde_json::Value, sql: &str) -> SqlRun {
        let started = Instant::now();
        let Some(hook) = self.sql_hook() else {
            return SqlRun {
                hook: None,
                started,
            };
        };
        let connection = self.connection_name(arguments);
        let run = SqlRun {
            hook: Some((hook, connection, sql.to_owned())),
            started,
        };
        run.tell(SqlStatus::Running, None, None).await;
        run
    }

    /// Tells the host how the query ended.
    pub(super) async fn sql_settled(
        &self,
        run: &SqlRun,
        executed: &Result<ExecutedQuery, ToolError>,
        cancelled: bool,
    ) {
        match executed {
            Ok(_) if cancelled => run.tell(SqlStatus::Cancelled, None, None).await,
            Ok(executed) => {
                run.tell(SqlStatus::Ok, Some(executed.result.clone()), None)
                    .await;
            }
            Err(error) => {
                let said = error.to_string();
                let status = if cancelled || said.ends_with("query cancelled") {
                    SqlStatus::Cancelled
                } else if said.contains(SAFETY_REFUSAL) {
                    SqlStatus::Refused
                } else {
                    SqlStatus::Error
                };
                run.tell(status, None, Some(said)).await;
            }
        }
    }

    /// Tells the host the data-sharing gate refused a call before any
    /// database was reached.
    pub(super) async fn sql_gate_refused(&self, arguments: &serde_json::Value) {
        let Some(hook) = self.sql_hook() else { return };
        let sql = arguments
            .get("sql")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let run = SqlRun {
            hook: Some((hook, self.connection_name(arguments), sql)),
            started: Instant::now(),
        };
        run.tell(
            SqlStatus::Refused,
            None,
            Some(ToolError::DataSharingDisabled.to_string()),
        )
        .await;
    }
}

impl SqlRun {
    async fn tell(&self, status: SqlStatus, result: Option<QueryResult>, error: Option<String>) {
        let Some((hook, connection, sql)) = &self.hook else {
            return;
        };
        let elapsed_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        hook(SqlEvent {
            tool: SQL_EVENT_TOOL,
            connection: connection.clone(),
            sql: sql.clone(),
            status,
            result,
            elapsed_ms,
            error,
        })
        .await;
    }
}
