//! An API key the user typed for the OS keyring, held only until the write is
//! confirmed. It deliberately has no `Debug`, `Clone`, or `Serialize`, so it
//! cannot reach a log, a snapshot, or a rendered file by accident.

pub(crate) struct PendingKey {
    name: String,
    value: String,
}

impl PendingKey {
    pub(crate) fn new(name: String, value: String) -> Self {
        Self { name, value }
    }

    /// The keyring entry name — safe to show.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn value(&self) -> &str {
        &self.value
    }
}
