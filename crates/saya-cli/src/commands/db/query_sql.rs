//! `saya query`: bounded read-only SQL run directly, bypassing the agent.

use crate::{
    config::runtime::RuntimeConfig,
    interactive::sql_operation::{self, SqlOperationPhase},
    render::{RenderFormat, TerminalEvent},
};
use saya_store::{AuditOperation, AuditStatus, SqliteStateStore};
use saya_types::ConnectionError;
use std::{path::PathBuf, time::Instant};

use super::state;
use crate::commands::output::{emit, failure, failure_message};

pub(in crate::commands) async fn run(
    sql: Option<String>,
    file: Option<PathBuf>,
    runtime: &RuntimeConfig,
    format: RenderFormat,
    can_prompt: bool,
    state_db: &SqliteStateStore,
) -> Result<i32, Box<dyn std::error::Error>> {
    let sql = crate::commands::query_input::input(sql, file)?;
    if sql.trim().is_empty() {
        return Err("query requires --sql or --file".into());
    }
    let Some(profile) = runtime.resolved.profile.as_ref() else {
        return failure(
            4,
            ConnectionError::invalid_configuration("query requires a selected profile"),
            format,
        );
    };
    let started = Instant::now();
    let profile_name = runtime.resolved.profile_name.as_deref().unwrap_or("none");
    let identity = state::identity(profile_name, profile, &runtime.cache_scope);
    match sql_operation::execute_resolved(runtime, profile, &sql, can_prompt).await {
        Err(error) => {
            state::audit(
                state_db,
                &identity,
                AuditOperation::Query,
                AuditStatus::Failure,
                started.elapsed(),
                None,
                None,
                format,
            )
            .await;
            let code = match error.phase() {
                Some(SqlOperationPhase::Connect) => 3,
                Some(SqlOperationPhase::Build | SqlOperationPhase::Execute) | None => 4,
            };
            failure_message(code, error.to_string(), format)
        }
        Ok(result) => {
            state::audit(
                state_db,
                &identity,
                AuditOperation::Query,
                AuditStatus::Success,
                started.elapsed(),
                Some(result.rows.len()),
                Some(result.truncated),
                format,
            )
            .await;
            emit(TerminalEvent::QueryResult { result }, format);
            Ok(0)
        }
    }
}
