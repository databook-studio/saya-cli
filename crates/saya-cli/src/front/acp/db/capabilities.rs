//! What `initialize` says about the database extensions, and the client's
//! opt-in to SQL events.

use serde_json::{Map, Value, json};

use super::connections::MAX_CONNECTIONS;
use super::fields::KINDS;
use super::sql_wire;

/// Adds the database extensions to `agentCapabilities._meta.saya`.
pub(in crate::front::acp) fn capabilities(saya: &mut Map<String, Value>) {
    saya.insert(
        "hostConnections".into(),
        json!({ "maxConnections": MAX_CONNECTIONS, "kinds": KINDS }),
    );
    saya.insert(
        "sqlEvents".into(),
        json!({ "maxRows": sql_wire::max_rows(), "maxBytes": sql_wire::MAX_BYTES }),
    );
}

/// Whether the client advertised it takes SQL events: a literal `true` at
/// `clientCapabilities._meta.saya.sqlEvents`, nothing looser.
pub(in crate::front::acp) fn client_sql_events(params: &Value) -> bool {
    params.pointer("/clientCapabilities/_meta/saya/sqlEvents") == Some(&Value::Bool(true))
}
