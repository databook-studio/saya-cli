//! Data-derived turns: which turns read database data, and where their words
//! may be sent. Every front and every request over earlier turns asks here.

use saya_agent::AgentEvent;
use saya_config::ResolvedAi;

/// Whether `event` says the turn read database data: a call to a tool that
/// returns it, or saved database knowledge supplied to the request.
pub(crate) fn reads_data(event: &AgentEvent) -> bool {
    match event {
        AgentEvent::ToolRequested { effect, .. } => {
            effect.is_some_and(|effect| effect.database_data)
        }
        AgentEvent::KnowledgeSupplied { contracts, .. } => !contracts.is_empty(),
        _ => false,
    }
}

/// Whether `ai`'s endpoint may receive query data.
pub(crate) fn data_allowed(ai: &ResolvedAi) -> bool {
    crate::agent::turn_config::query_data_allowed_for_endpoint(
        ai.provider,
        ai.base_url.as_deref(),
        ai.allow_data_sharing,
    )
}

/// Whether the words of a turn may go to an endpoint that `allowed` states.
pub(crate) fn may_send(data_derived: bool, allowed: bool) -> bool {
    allowed || !data_derived
}

/// The endpoint for a side request over earlier turns: the side role's, unless
/// it may not receive query data and the chat's own may.
pub(crate) fn side_or_main(side: Option<ResolvedAi>, main: ResolvedAi) -> ResolvedAi {
    match side {
        Some(side) if data_allowed(&side) || !data_allowed(&main) => side,
        _ => main,
    }
}

#[cfg(test)]
#[path = "data_replay_tests.rs"]
mod tests;
