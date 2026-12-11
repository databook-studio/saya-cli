impl DatabaseTools {
    /// Attaches a contained workspace to the toolset. Test fixtures bind one
    /// here; production composes its workspace through the coding surfaces.
    #[cfg(test)]
    pub(crate) fn with_workspace(mut self, workspace: Option<Arc<Workspace>>) -> Self {
        self.read_witnesses.clear();
        self.workspace = workspace;
        self
    }

    /// Attaches an already-built checkpoint recorder for direct file-tool
    /// edits. `None` — every construction that has not attached one —
    /// leaves behaviour identical: no capture, no cleanup, no `recovery`
    /// field in any result. The session wiring went with the deleted turn
    /// body; the sibling tests build recorders here directly.
    #[cfg(test)]
    pub(in crate::agent::tools) fn with_checkpoints(
        mut self,
        checkpoints: Option<super::workspace::checkpoint::CheckpointRecorder>,
    ) -> Self {
        self.set_checkpoints(checkpoints);
        self
    }

    /// Replaces the checkpoint recorder in place: a job's before-image
    /// recorder is built after composition, from the workspace this toolset
    /// already holds.
    pub(in crate::agent::tools) fn set_checkpoints(
        &mut self,
        checkpoints: Option<super::workspace::checkpoint::CheckpointRecorder>,
    ) {
        self.checkpoints = checkpoints;
    }

    /// The workspace this toolset is bound to, when one was attached.
    pub(in crate::agent::tools) fn workspace_handle(&self) -> Option<Arc<Workspace>> {
        self.workspace.clone()
    }

    /// The read-witness store this toolset shares with the run's shell, so a
    /// shell view of a file guards a later edit exactly as a `read` does.
    pub(in crate::agent::tools) fn read_witnesses_handle(&self) -> Arc<super::workspace::ReadWitnesses> {
        Arc::clone(&self.read_witnesses)
    }

    /// Replaces the read-witness store, joining the toolset to the run's one.
    pub(in crate::agent::tools) fn with_read_witnesses(
        mut self,
        witnesses: Arc<super::workspace::ReadWitnesses>,
    ) -> Self {
        self.read_witnesses = witnesses;
        self
    }

    /// Attaches this job's own shell-output spool directory, the only place
    /// outside the workspace `read` and `grep` may reach.
    pub(crate) fn with_spool_dir(mut self, dir: Option<std::path::PathBuf>) -> Self {
        self.spool_dir = dir;
        self
    }

    /// Test seam: installs a callback between anchor resolution and the
    /// guarded commit, simulating a concurrent writer.
    #[cfg(test)]
    pub(in crate::agent::tools) fn with_before_commit(
        mut self,
        hook: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Self {
        self.before_commit = hook;
        self
    }
}
