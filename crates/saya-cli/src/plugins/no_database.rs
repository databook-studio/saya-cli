//! The database plugin in a build without the `databases` feature: absent.
//!
//! A session or composition holds a database budget whether or not the build
//! has a database plugin to spend it, so the budget stays as one empty value —
//! there is no table to resolve and nothing to spend.

use crate::config::runtime::RuntimeConfig;

/// The work one turn's database use may spend: nothing, in this build.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DatabaseBudget;

impl DatabaseBudget {
    /// A chat turn's budget.
    pub(crate) fn of(_runtime: &RuntimeConfig) -> Self {
        Self
    }

    /// The `ask` surface's budget.
    pub(crate) fn ask(_runtime: &RuntimeConfig) -> Self {
        Self
    }

    /// The budget of a composition that states no table of its own.
    #[cfg(test)]
    pub(crate) fn defaults() -> Self {
        Self
    }
}
