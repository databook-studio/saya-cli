#[async_trait]
impl ToolExecutor for RunTools {
    async fn execute(
        &self,
        name: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value, ToolError> {
        self.execute_with_context(
            name,
            arguments,
            ToolExecutionContext {
                result_cap: self.database.context_byte_budget,
                cancellation: CancellationToken::new(),
            },
        )
        .await
    }

    async fn execute_with_result_cap(
        &self,
        name: &str,
        arguments: serde_json::Value,
        result_cap: usize,
    ) -> Result<serde_json::Value, ToolError> {
        self.execute_with_context(
            name,
            arguments,
            ToolExecutionContext {
                result_cap,
                cancellation: CancellationToken::new(),
            },
        )
        .await
    }

    async fn execute_with_context(
        &self,
        name: &str,
        arguments: serde_json::Value,
        context: ToolExecutionContext,
    ) -> Result<serde_json::Value, ToolError> {
        // The allow list first, before every member: a name this surface did
        // not advertise is unknown here, the same refusal an uncomposed member
        // gets. The list only removes, so this can never admit a call the
        // members below would have refused.
        if !self.admits(name) {
            return Err(ToolError::UnsupportedTool);
        }
        match name {
            "http_fetch" | "http_download" => match &self.fetch {
                Some(fetch) => fetch.execute_with_context(name, arguments, context).await,
                None => Err(ToolError::UnsupportedTool),
            },
            // The session task list: whole-list replace against the shared
            // cell. Absent outside a session — a run has no session list —
            // where the name refuses as unknown, the hidden-not-advertised
            // discipline at dispatch.
            "checklist" => match &self.tasks {
                Some(tasks) => {
                    crate::interactive::session::tasks::TasksSet::new(tasks.clone())
                        .execute(name, arguments)
                        .await
                }
                None => Err(ToolError::UnsupportedTool),
            },
            _ => {
                self.database
                    .execute_with_context(name, arguments, context)
                    .await
            }
        }
    }
}
