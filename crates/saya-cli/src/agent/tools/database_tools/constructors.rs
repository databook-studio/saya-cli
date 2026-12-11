impl DatabaseTools {
    /// A tool set for one child — or the read-only root — bound to that
    /// surface's workspace root and nothing else; no connection can be
    /// selected.
    pub(in crate::agent::tools) fn for_child_checkout(workspace: Arc<Workspace>) -> Self {
        Self::assemble(SqlParts::bare(), Some(workspace))
    }

    /// The tool set every constructor starts from.
    fn assemble(sql: SqlParts, workspace: Option<Arc<Workspace>>) -> Self {
        Self {
            workspace_tasks: Arc::default(),
            read_witnesses: Arc::default(),
            sql,
            workspace,
            checkpoints: None,
            spool_dir: None,
            #[cfg(test)]
            before_commit: None,
            context_byte_budget: saya_agent::AgentLimits::default().context_byte_budget,
        }
    }
}
