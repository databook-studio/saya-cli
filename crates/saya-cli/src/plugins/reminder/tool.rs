//! `reminder`: one bounded request to the host, and its checked answer.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{
    LocalStateEffect, ToolConcurrency, ToolDefinition, ToolEffect, ToolError, ToolExecutionContext,
    ToolExecutor,
};
use serde_json::{Value, json};

use super::{answer, arguments};
use crate::chat::ReminderHost;

pub(super) const NAME: &str = "reminder";

/// How long the host has to answer.
const WAIT: Duration = Duration::from_secs(30);

pub(super) fn definition() -> ToolDefinition {
    ToolDefinition {
        name: NAME.into(),
        description: "Set, list or cancel the user's reminders. To set, give in_seconds (timer) \
                      or at (local time). If you do not know the current date and time, list \
                      first: every answer carries it."
            .into(),
        read_only: true,
        parameters: json!({
            "type": "object",
            "properties": {
                "action": {"type": "string", "enum": ["set", "list", "cancel"]},
                "text": {"type": "string", "description": "Up to 200 characters; optional for a timer."},
                "in_seconds": {"type": "integer", "minimum": arguments::MIN_SECONDS,
                               "maximum": arguments::MAX_SECONDS},
                "at": {"type": "string", "description": "YYYY-MM-DDTHH:MM"},
                "repeat": {"type": "string", "enum": arguments::REPEATS},
                "id": {"type": "string"}
            },
            "required": ["action"],
            "additionalProperties": false
        }),
        // It changes no file and runs nothing, so it works in every mode and
        // asks no approval.
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: LocalStateEffect::None,
        },
        concurrency: ToolConcurrency::Serial,
        completion: Some("reminders answered".into()),
    }
}

pub(super) struct ReminderTool {
    host: Arc<dyn ReminderHost>,
}

impl ReminderTool {
    pub(super) fn new(host: Arc<dyn ReminderHost>) -> Self {
        Self { host }
    }
}

impl ReminderTool {
    async fn run(
        &self,
        name: &str,
        arguments: Value,
        context: Option<&ToolExecutionContext>,
    ) -> Result<Value, ToolError> {
        if name != NAME {
            return Err(ToolError::UnsupportedTool);
        }
        let (action, request) = arguments::parse(&arguments)?;
        let asked = tokio::time::timeout(WAIT, self.host.remind(request));
        let answered = match context {
            Some(context) => tokio::select! {
                answered = asked => answered,
                () = context.cancellation.cancelled() => {
                    return Err(ToolError::Runner("the turn was cancelled".into()));
                }
            },
            None => asked.await,
        };
        let raw = answered
            .map_err(|_| {
                let seconds = WAIT.as_secs();
                ToolError::Runner(format!("the app did not answer within {seconds} seconds"))
            })?
            .map_err(|reason| ToolError::Runner(format!("reminders failed: {reason}")))?;
        answer::checked(action, &raw)
            .ok_or_else(|| ToolError::Runner("the app's answer was not understood".into()))
    }
}

#[async_trait]
impl ToolExecutor for ReminderTool {
    async fn execute(&self, name: &str, arguments: Value) -> Result<Value, ToolError> {
        self.run(name, arguments, None).await
    }

    async fn execute_with_context(
        &self,
        name: &str,
        arguments: Value,
        context: ToolExecutionContext,
    ) -> Result<Value, ToolError> {
        self.run(name, arguments, Some(&context)).await
    }
}
