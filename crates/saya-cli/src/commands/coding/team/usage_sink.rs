//! The tokens a writing worker's own run reports, told to the team.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{AgentEvent, AgentEventSink};

use super::TeamHub;

/// Hears a writer's run and adds the usage each of its provider calls reports
/// to that worker's tokens.
pub(crate) struct UsageSink {
    hub: Arc<TeamHub>,
    agent: String,
}

impl UsageSink {
    pub(crate) fn new(hub: Arc<TeamHub>, agent: &str) -> Self {
        Self {
            hub,
            agent: agent.to_owned(),
        }
    }
}

#[async_trait]
impl AgentEventSink for UsageSink {
    async fn emit(&self, event: AgentEvent) {
        if let AgentEvent::Usage { usage, .. } = event {
            self.hub
                .note_usage(&self.agent, usage.input_tokens, usage.output_tokens);
        }
    }
}
