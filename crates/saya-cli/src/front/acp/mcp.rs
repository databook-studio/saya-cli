//! The configured MCP servers as one session sees them: listed in
//! `_saya/sessionDetails` and switched on or off with `_saya/mcp/setEnabled`.
//!
//! The switch is the session's alone. It changes what the next request offers
//! the model and what the run will serve; it writes no configuration and
//! touches no other session. A status names the server and how it stands,
//! never its command, arguments or any value it was handed.

use std::rc::Rc;

use serde_json::{Value, json};

use super::server::Server;
use super::session::Session;
use super::wire::{self, INVALID_PARAMS};
use crate::mcp::client::{ServerState, ServerStatus};

/// The most servers one answer lists.
pub(super) const MAX_SERVERS: usize = 32;
/// The longest failure reason, in characters.
pub(super) const MAX_ERROR_CHARS: usize = crate::mcp::client::MAX_ERROR_CHARS;

pub(super) fn row(status: &ServerStatus) -> Value {
    let mut row = json!({
        "name": status.name,
        "status": status.state.as_str(),
        "tools": status.tools,
    });
    if status.needs_sign_in {
        row["needsSignIn"] = json!(true);
    }
    if status.timed_out {
        row["timedOut"] = json!(true);
    }
    if let Some(error) = &status.error {
        row["error"] = json!(error);
    }
    row
}

/// The `mcpServers` of a session's details: the run's own statuses, or, where
/// the run composed no client although servers are configured (a mode that
/// reaches no server), each one as disabled and saying why.
pub(super) fn servers(session: &Session) -> Vec<Value> {
    if let Some(mcp) = session.mcp() {
        return mcp.status().iter().take(MAX_SERVERS).map(row).collect();
    }
    session
        .runtime
        .resolved
        .mcp_servers
        .servers
        .iter()
        .take(MAX_SERVERS)
        .map(|server| {
            row(&ServerStatus {
                name: server.name().to_owned(),
                state: ServerState::Disabled,
                tools: 0,
                error: Some("not available in this session's mode".to_owned()),
                needs_sign_in: false,
                timed_out: false,
            })
        })
        .collect()
}

impl Server {
    /// The `_saya/mcp/*` requests; `None` for any other method.
    pub(super) fn mcp_request(
        self: &Rc<Self>,
        id: &Value,
        method: &str,
        params: &Value,
    ) -> Option<Option<String>> {
        Some(match method {
            "_saya/mcp/setEnabled" => self.set_mcp_enabled(id, params),
            "_saya/mcp/list" => self.mcp_list(id, params),
            "_saya/mcp/test" => self.mcp_test(id, params),
            "_saya/mcp/cancelTest" => self.mcp_cancel_test(id, params),
            _ => return self.mcp_signing(id, method, params),
        })
    }

    /// `_saya/mcp/setEnabled {sessionId, name, enabled}`: answers `{enabled}`,
    /// the state now in force. An unknown server, or a missing field, is
    /// `-32602`.
    pub(super) fn set_mcp_enabled(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return invalid("name is required");
        };
        let Some(enabled) = params.get("enabled").and_then(Value::as_bool) else {
            return invalid("enabled is required and must be true or false");
        };
        let known = session
            .mcp()
            .is_some_and(|mcp| mcp.set_enabled(name, enabled));
        if !known {
            return invalid("no MCP server with that name is available to this session");
        }
        // Kept on the session, so a run it rolls over to starts the same way.
        let mut off = session.mcp_off.borrow_mut();
        if enabled {
            off.remove(name);
        } else {
            off.insert(name.to_owned());
        }
        Some(wire::response(id, json!({ "enabled": enabled })))
    }
}
