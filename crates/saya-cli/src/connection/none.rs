//! The connection set in a build without the `databases` feature: always empty.

/// The databases a run resolved. This build links no connector, so the set is
/// empty by construction and nothing can be inserted.
#[derive(Debug, Default)]
pub(crate) struct ConnectionRegistry;

impl ConnectionRegistry {
    /// An empty set; the primary name is never resolved.
    pub(crate) fn new(_primary: impl Into<String>) -> Self {
        Self
    }

    /// The primary connection's configured name: empty, as it is stated when a
    /// run names none.
    pub(crate) fn primary_name(&self) -> &str {
        ""
    }
}
