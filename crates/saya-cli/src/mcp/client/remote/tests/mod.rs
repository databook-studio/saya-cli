//! The remote transport, against a scripted loopback server.

pub(crate) mod fake;
pub(crate) mod harness;

mod bounds;
mod secrets;
mod sse;
mod transport;
