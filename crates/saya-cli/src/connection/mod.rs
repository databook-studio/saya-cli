databases! {
mod build;
mod registry;
}
// Without databases a run still names its connection set, and the set is
// always empty (`none.rs`).
no_databases! {
mod none;
}

databases! {
pub(crate) use build::build_registry;
}
no_databases! {
pub(crate) use none::ConnectionRegistry;
}
databases! {
#[allow(unused_imports)]
pub(crate) use registry::{ConnectionEntry, ConnectionRegistry, OperationEntry};
}
