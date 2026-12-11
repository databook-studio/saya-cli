//! Without the `databases` feature `saya acp` has no database extensions: no
//! host-provided connections and no structured SQL events. Nothing here is
//! advertised, parsed or retained, so a `_meta.saya.connections` a host sends
//! is an ordinary unknown `_meta` key that is never read.

use std::sync::Arc;

use serde_json::{Map, Value};

use super::front::Sink;
use crate::chat::db::SqlEvents;
use crate::interactive::session::line_chat::LineSession;

/// No connection a host could provide exists in this build.
pub(super) enum HostConnections {}

/// Nothing is advertised.
pub(super) fn capabilities(_saya: &mut Map<String, Value>) {}

/// A client cannot opt in to what does not exist.
pub(super) fn client_sql_events(_params: &Value) -> bool {
    false
}

/// `_meta.saya.connections` is not read.
pub(super) fn parse(_params: &Value) -> Result<Option<HostConnections>, String> {
    Ok(None)
}

pub(super) fn apply(_parts: &mut LineSession, host: Option<&HostConnections>) {
    if let Some(never) = host {
        match *never {}
    }
}

/// No connection was provided, so none is reported.
pub(super) fn status(
    _host: Option<&HostConnections>,
    _skipped: &[(String, String)],
) -> Option<Value> {
    None
}

/// No SQL event reaches a host in this build.
pub(super) fn sql_events(_sink: &Arc<Sink>) -> Option<SqlEvents> {
    None
}

#[cfg(test)]
#[path = "db_none_tests.rs"]
mod tests;
