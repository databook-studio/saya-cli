//! The database half of `saya acp`, behind one module boundary: host-provided
//! connections (`_meta.saya.connections`) and structured SQL events
//! (`_meta.saya.sql`). A build without the `databases` feature compiles
//! `db_none.rs` instead, where none of it exists.

mod capabilities;
mod connections;
mod fields;
mod sql_events;
mod sql_wire;

pub(super) use capabilities::{capabilities, client_sql_events};
pub(super) use connections::{HostConnections, apply, parse, status};
pub(super) use sql_events::sql_events;

#[cfg(test)]
mod support;

#[cfg(test)]
#[path = "connections_tests.rs"]
mod connections_tests;

#[cfg(test)]
#[path = "host_connections_tests.rs"]
mod host_connections_tests;

#[cfg(test)]
#[path = "sql_events_tests.rs"]
mod sql_events_tests;

#[cfg(test)]
#[path = "sql_bypass_tests.rs"]
mod sql_bypass_tests;

#[cfg(test)]
#[path = "sql_wire_tests.rs"]
mod sql_wire_tests;

#[cfg(test)]
#[path = "transcript_tests.rs"]
mod transcript_tests;

#[cfg(test)]
#[path = "host_connections_scope_tests.rs"]
mod host_connections_scope_tests;

#[cfg(test)]
#[path = "sql_bounds_tests.rs"]
mod sql_bounds_tests;

#[cfg(test)]
#[path = "host_connections_status_tests.rs"]
mod host_connections_status_tests;

#[cfg(test)]
#[path = "data_derived_tests.rs"]
mod data_derived_tests;

#[cfg(test)]
#[path = "data_routes_tests.rs"]
mod data_routes_tests;
