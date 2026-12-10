//! A session the server forgot.
//!
//! A server may end a session at any time; the spec says it then answers `404`
//! to a request that carries the old id. The transport re-runs the handshake it
//! last performed — a freshly built `initialize` request with an id of its own,
//! then `initialized` — and the caller retries its request once. This is bounded on both sides: the retry
//! happens at most once per request, and the handshake it replays is one
//! exchange plus one notification, so a server that keeps forgetting costs two
//! requests and then an error, never a loop.

use reqwest::StatusCode;
use serde_json::{Value, json};

use super::REMOTE_PROTOCOL_VERSION;
use super::wire::Wire;
use crate::mcp::client::protocol;

/// Where the ids of re-initialise requests start: far above the ids the client
/// counts up from, and below what every JSON reader keeps exactly (2^53).
pub(super) const FIRST_RESUME_ID: u64 = 1 << 40;

/// The `initialize` request's id, when `frame` is one.
pub(super) fn initialize_id(frame: &[u8]) -> Option<u64> {
    // A cheap test first: most frames are tool calls and need no parse.
    if !frame.windows(12).any(|window| window == b"\"initialize\"") {
        return None;
    }
    let value: Value = serde_json::from_slice(frame).ok()?;
    if value["method"] == "initialize" {
        value["id"].as_u64()
    } else {
        None
    }
}

impl Wire {
    /// Starts a new session with a freshly built `initialize` request: a new
    /// id, so a server that remembers the old one is not confused. The old
    /// session id has already been dropped, so the request carries none.
    pub(super) async fn resume(&mut self, token: Option<&str>) -> Result<(), String> {
        if !self.initialized {
            return Err("the server ended the session (HTTP 404)".to_owned());
        }
        self.resume_id += 1;
        let id = self.resume_id;
        let frame = protocol::request(
            id,
            "initialize",
            protocol::initialize_params(REMOTE_PROTOCOL_VERSION),
        );
        let response = self.send(&frame, token).await?;
        if response.status() == StatusCode::NOT_FOUND || !response.status().is_success() {
            return Err(format!(
                "the server would not start a new session (HTTP {})",
                response.status().as_u16()
            ));
        }
        self.accept(response, Some(id)).await?;
        let notice = serde_json::to_vec(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {},
        }))
        .map_err(|_| "the handshake could not be rebuilt".to_owned())?;
        let response = self.send(&notice, token).await?;
        self.accept(response, None).await.map(|_| ())
    }
}
