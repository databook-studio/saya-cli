//! Finding local model runtimes on this machine, on request only.
//!
//! Discovery runs when the user asks for it (`saya setup`, or `saya config
//! doctor --task ai --discover-local`) and never at start-up or in a headless
//! run. It probes loopback only, on each runtime's default port, bounded in
//! time, bytes, entries and concurrency, through the one bounded fetcher the
//! model pickers use.

mod discover;
mod identify;
mod target;
mod warn;

#[cfg(test)]
mod discover_tests;
#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod identify_tests;
#[cfg(test)]
mod target_tests;
#[cfg(test)]
mod warn_tests;

#[allow(unused_imports)]
pub(crate) use discover::{Limits, discover, discover_blocking, discover_with};
#[allow(unused_imports)]
pub(crate) use target::{Runtime, Target, TargetError, default_targets};
#[allow(unused_imports)]
pub(crate) use warn::{DATA_SHARING_NOTE, tool_note};

/// Whether a model is known to call tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolSupport {
    Yes,
    No,
    /// The runtime does not say; nothing is claimed.
    Unknown,
}

/// One model a runtime serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalModel {
    pub(crate) id: String,
    pub(crate) tools: ToolSupport,
}

/// A runtime that answered as itself, and the models it serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) runtime: Runtime,
    /// The base URL the config would carry: no trailing slash.
    pub(crate) base_url: String,
    pub(crate) models: Vec<LocalModel>,
    /// More models than the entry cap were listed; the rest were dropped.
    pub(crate) truncated: bool,
}
