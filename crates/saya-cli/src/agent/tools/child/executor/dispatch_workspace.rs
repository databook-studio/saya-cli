//! The child executor's workspace doors: the search, delete and workspace
//! routes `execute_with_context` hands a name to, plus the plugin route and
//! the names the plain door hands on. Split from the dispatch trait impl so
//! each file stays one concern.

use super::*;

impl ChildTools {
    /// The executor that owns `name` among the active plugins, or the
    /// unknown-tool refusal: a name no active plugin delivers has no route
    /// here, exactly as a name this surface never advertised has none.
    pub(super) fn plugin_route(&self, name: &str) -> Result<Arc<dyn ToolExecutor>, ToolError> {
        self.plugins
            .as_ref()
            .and_then(|plugins| plugins.route(name))
            .ok_or(ToolError::UnsupportedTool)
    }

    /// `grep` and `glob`: validated, then run over the checkout with the
    /// coding owner's private prefixes excluded.
    pub(super) async fn execute_search(
        &self,
        name: &str,
        arguments: serde_json::Value,
        context: saya_agent::ToolExecutionContext,
    ) -> Result<serde_json::Value, ToolError> {
        workspace::validate_search(name, &arguments, &context)?;
        let private_prefixes = if let Some(coding) = &self.coding {
            coding
                .search_private_prefixes(&context.cancellation)
                .await?
        } else {
            Vec::new()
        };
        workspace::execute_search(&self.tools, name, &arguments, context, private_prefixes).await
    }

    /// `delete`: admitted as a mutation, then removed through the coding owner.
    pub(super) async fn execute_delete(
        &self,
        arguments: serde_json::Value,
        context: saya_agent::ToolExecutionContext,
    ) -> Result<serde_json::Value, ToolError> {
        self.admit_mutation(&arguments)?;
        let coding = self
            .coding
            .as_ref()
            .ok_or_else(|| ToolError::NoEffect(Box::new(ToolError::UnsupportedTool)))?;
        workspace::delete_owned(coding, arguments, context).await
    }

    /// The workspace tools: a write, edit or notebook edit is admitted first
    /// and settled after; a refusal that proves no effect says so.
    pub(super) async fn execute_workspace(
        &self,
        name: &str,
        arguments: serde_json::Value,
        context: saya_agent::ToolExecutionContext,
    ) -> Result<serde_json::Value, ToolError> {
        // The notebook edit is admitted exactly as `edit` is: it is the
        // same write, over one cell's bytes.
        let mutation = matches!(name, "write" | "edit" | "notebook_edit" | "create_document");
        if mutation {
            self.admit_mutation(&arguments)?;
        }
        let cancellation = context.cancellation.clone();
        let result_cap = context.result_cap;
        match workspace::execute_with_context(&self.tools, name, &arguments, context).await {
            Ok(result) if mutation => {
                self.after_workspace_mutation(name, result, &cancellation, result_cap)
                    .await
            }
            Err(error) if mutation && super::super::no_effect::proves_no_effect(&error) => {
                Err(ToolError::NoEffect(Box::new(error)))
            }
            outcome => outcome,
        }
    }
}

/// The names this door hands to the context door: the workspace and web tools,
/// and the two standard database tools where the build has a database. Without
/// one a database name is unknown here, and must not be handed on — the
/// context door would hand it straight back.
pub(super) fn serves_with_context(name: &str) -> bool {
    matches!(
        name,
        "delete"
            | "read"
            | "list"
            | "write"
            | "edit"
            | "notebook_edit"
            | "create_document"
            | "glob"
            | "grep"
            | "web_fetch"
            | "web_search"
    ) || (cfg!(feature = "databases") && matches!(name, "schema_discovery" | "bounded_sql_query"))
}
