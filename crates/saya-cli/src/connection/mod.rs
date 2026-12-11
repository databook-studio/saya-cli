#[cfg(feature = "databases")]
mod build;
#[cfg(feature = "databases")]
mod registry;
// Without databases a run still names its connection set, and the set is
// always empty (`none.rs`).
#[cfg(not(feature = "databases"))]
mod none;

#[cfg(feature = "databases")]
pub(crate) use build::build_registry;
#[cfg(not(feature = "databases"))]
pub(crate) use none::ConnectionRegistry;
#[cfg(feature = "databases")]
#[allow(unused_imports)]
pub(crate) use registry::{ConnectionEntry, ConnectionRegistry, OperationEntry};
