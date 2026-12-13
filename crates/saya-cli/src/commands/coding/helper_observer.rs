//! What a surface may watch of the helpers a run starts: each one's start and
//! how it ended. The `helpers` tool states both as it runs; a surface that
//! shows helpers as sessions of their own (the editor protocol) installs an
//! observer once, and a run with none states nothing.

/// How a helper ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HelperEnd {
    Done,
    Failed,
    Cancelled,
}

/// A surface's view of helpers. Called from the run's own task, so a method
/// only hands the fact on: it must not wait.
pub(crate) trait HelperObserver: Send + Sync {
    /// Helper `agent` was admitted with this assignment.
    fn started(&self, agent: &str, description: &str, prompt: &str);

    /// Helper `agent` ended, with what it reported (or why it could not).
    fn finished(&self, agent: &str, end: HelperEnd, report: &str);
}
