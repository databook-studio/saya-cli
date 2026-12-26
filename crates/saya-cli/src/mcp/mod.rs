//! `saya mcp serve`: a stdio MCP server over the same typed
//! operations the CLI uses, with the same policy paths — bounded reads, the
//! startup allowlist, and the data-sharing gate. [`policy`] holds the bounds
//! and the allowlist; [`transport`] is the bounded stdio bridge; [`tools`]
//! is the tool dispatch; [`schema_tool`], [`query_tool`], [`context_tools`], and
//! [`replay_tools`] are the bodies. stdout carries protocol frames only;
//! logs go to stderr.

pub(crate) mod auth_command;
pub(crate) mod client;
mod environment;
mod list;
pub(crate) mod manage;
pub(crate) mod oauth;
pub(crate) mod program;
pub(crate) mod statement;
pub(crate) mod terminal;

#[cfg_attr(feature = "databases", path = "host.rs")]
#[cfg_attr(not(feature = "databases"), path = "host_none.rs")]
pub(crate) mod host;
#[cfg(feature = "databases")]
pub(crate) use host::serve;
