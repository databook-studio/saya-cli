//! The production [`CandidateExecutor`]: a nominated statement run over a live
//! connector for the active profile, for the vote across candidate attempts.

use super::super::question_scope::QuestionScope;
use super::super::turn_config::{AgentRuntimeError, PromptOverrides};
use crate::agent::db::decide::CandidateExecutor;
use crate::agent::db::profile;
use async_trait::async_trait;
use saya_connectors::{ConnectorOptions, DatabaseConnector, build_connector_with_prompt};
use saya_types::{QueryRequest, QueryResult, SqlDialect};

/// Builds a connected [`LiveCandidateExecutor`] for the active profile and
/// returns it with the profile's dialect. Mirrors how
/// `commands::connection::build` builds a connector for `query`.
pub(super) async fn build_executor(
    runtime: &crate::config::runtime::RuntimeConfig,
    overrides: &PromptOverrides,
    can_prompt: bool,
    scope: &QuestionScope,
) -> Result<(LiveCandidateExecutor, SqlDialect), AgentRuntimeError> {
    let (_name, profile) = profile::selected(runtime, overrides.profile.as_ref())?;
    let Some(profile) = profile else {
        return Err(AgentRuntimeError::Configuration(
            "candidates requires a selected profile".into(),
        ));
    };
    let resolver = runtime.secret_resolver();
    let settings = ConnectorOptions {
        query_timeout_seconds: runtime.resolved.query_timeout_seconds,
        read_only: runtime.resolved.read_only,
        ..Default::default()
    };
    let connector = build_connector_with_prompt(&profile, &resolver, settings, can_prompt)
        .await
        .map_err(|error| AgentRuntimeError::Database(error.to_string()))?;
    connector
        .connect()
        .await
        .map_err(|error| AgentRuntimeError::Database(error.to_string()))?;
    let dialect = connector.dialect();
    Ok((
        LiveCandidateExecutor {
            connector,
            max_rows: runtime.resolved.max_rows,
            cancellation: scope.cancellation(),
        },
        dialect,
    ))
}

/// Runs a nominated statement against the active profile's connection.
///
/// Limitation: with `--include-profile`, a statement the agent ran against a
/// *different* profile will fail against this connection and return `None` —
/// that attempt simply does not vote. Safe degradation: a wrong result would be
/// far worse than a missing one, but multi-profile sessions get less from this.
pub(super) struct LiveCandidateExecutor {
    connector: Box<dyn DatabaseConnector>,
    max_rows: usize,
    cancellation: saya_agent::CancellationToken,
}

#[async_trait]
impl CandidateExecutor for LiveCandidateExecutor {
    async fn run(&self, sql: &str) -> Option<QueryResult> {
        if self.cancellation.is_cancelled() {
            return None;
        }
        let execution = self
            .connector
            .execute(QueryRequest::new(sql, self.max_rows));
        tokio::pin!(execution);
        tokio::select! {
            result = &mut execution => (!self.cancellation.is_cancelled()).then(|| result.ok()).flatten(),
            _ = self.cancellation.cancelled() => {
                let (_cancel, _settled) = tokio::join!(self.connector.request_cancel(), execution);
                None
            }
        }
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod live_tests;
