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

/// A helper that stopped on a cost: the limit it names, when it was one the
/// person set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CostStop(pub(crate) Option<super::PausedAt>);

/// What a helper was composed as, stated with its start: the facts a host shows
/// beside its row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct HelperFacts {
    /// The helper outlives the call that started it.
    pub(crate) background: bool,
    /// The endpoint profile it runs on.
    pub(crate) profile: String,
    pub(crate) provider: String,
    pub(crate) model: String,
    /// The helper type (`subagent_type`).
    pub(crate) agent_type: String,
    /// The skills whose instructions it was given, in the order asked.
    pub(crate) skills: Vec<String>,
    pub(crate) allow_write: bool,
}

/// A surface's view of helpers. Called from the run's own task, so a method
/// only hands the fact on: it must not wait.
pub(crate) trait HelperObserver: Send + Sync {
    /// Helper `agent` was admitted with this assignment.
    fn started(&self, agent: &str, description: &str, prompt: &str, facts: &HelperFacts);

    /// Helper `agent` ended, with what it reported (or why it could not), and
    /// the cost it stopped on when that ended it.
    fn finished(&self, agent: &str, end: HelperEnd, report: &str, cost: Option<&CostStop>);
}
