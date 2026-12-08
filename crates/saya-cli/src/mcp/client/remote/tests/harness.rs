//! A fake remote MCP server and the composition helpers its tests share.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use saya_agent::ApprovalPolicy;
use saya_config::{
    ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput, ResolvedMcpServers,
};
use serde_json::{Value, json};

use super::fake::{Recorded, Reply};
use crate::mcp::client::McpTools;
use crate::mcp::client::support::lane;

/// What the fake MCP endpoint at `/mcp` does. Cloning shares the mutable parts,
/// so a test can change what the server demands between calls.
#[derive(Clone)]
pub(crate) struct FakeMcp {
    pub(crate) sse: bool,
    pub(crate) session_id: Option<String>,
    pub(crate) bearer: Arc<Mutex<Option<String>>>,
    pub(crate) challenge: Option<String>,
    pub(crate) echo: Arc<dyn Fn(&Value) -> String + Send + Sync>,
}

impl FakeMcp {
    pub(crate) fn new() -> Self {
        Self {
            sse: false,
            session_id: None,
            bearer: Arc::new(Mutex::new(None)),
            challenge: None,
            echo: Arc::new(|arguments| format!("echo {arguments}")),
        }
    }

    pub(crate) fn require_bearer(&self, token: &str) {
        *self
            .bearer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(token.to_owned());
    }

    /// The handler for one request. Anything not under `/mcp` is a `404`.
    pub(crate) fn reply(&self, request: &Recorded) -> Reply {
        if request.path != "/mcp" {
            return Reply::status(404);
        }
        if request.method == "DELETE" {
            return Reply::status(200);
        }
        let required = self
            .bearer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(token) = required
            && request.header("authorization") != Some(&format!("Bearer {token}"))
        {
            let reply = Reply::status(401);
            return match &self.challenge {
                Some(challenge) => reply.with("WWW-Authenticate", challenge),
                None => reply,
            };
        }
        let body = request.json();
        let method = body["method"].as_str().unwrap_or_default();
        let id = body["id"].clone();
        if let Some(session) = &self.session_id
            && method != "initialize"
            && request.header("mcp-session-id") != Some(session)
        {
            return Reply::status(404);
        }
        let result = match method {
            "initialize" => json!({
                "protocolVersion": "2025-06-18",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "fake", "version": "1" }
            }),
            "notifications/initialized" => return Reply::status(202),
            "tools/list" => json!({ "tools": [{
                "name": "echo",
                "description": "Echoes its arguments.",
                "inputSchema": { "type": "object", "properties": { "text": { "type": "string" } } }
            }] }),
            "tools/call" => json!({
                "content": [{ "type": "text", "text": (self.echo)(&body["params"]["arguments"]) }]
            }),
            _ => {
                return self.wrap(
                    &id,
                    &json!({ "error": { "code": -32601, "message": "no" } }),
                    method,
                );
            }
        };
        self.wrap(&id, &json!({ "result": result }), method)
    }

    fn wrap(&self, id: &Value, answer: &Value, method: &str) -> Reply {
        let mut message = json!({ "jsonrpc": "2.0", "id": id });
        for (key, value) in answer.as_object().into_iter().flatten() {
            message[key] = value.clone();
        }
        let mut reply = if self.sse {
            let notice = b"data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/message\",\"params\":{}}\n\n".to_vec();
            // A server's own request that happens to reuse the caller's id.
            let imposter = format!(
                "data: {}\n\n",
                json!({ "jsonrpc": "2.0", "id": id, "method": "ping" })
            )
            .into_bytes();
            let real = format!("event: message\ndata: {message}\n\n").into_bytes();
            Reply::sse(vec![
                (Duration::ZERO, notice),
                (Duration::from_millis(5), imposter),
                (Duration::from_millis(5), real),
            ])
        } else {
            Reply::json(200, &message)
        };
        if method == "initialize"
            && let Some(session) = &self.session_id
        {
            reply = reply.with("Mcp-Session-Id", session);
        }
        reply
    }
}

/// The resolved table for `[mcp_servers.fake]` with `body` after its header.
pub(crate) fn servers(body: &str) -> ResolvedMcpServers {
    let toml = format!("[mcp_servers.fake]\n{body}\n");
    saya_config::resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(&toml).expect("fixture table parses")),
    )
    .expect("fixture table resolves")
    .mcp_servers
}

/// A client composed over `servers` with `vars` resolvable by name.
pub(crate) fn connect(
    servers: &ResolvedMcpServers,
    resolver: &MapSecretResolver,
) -> Option<Arc<McpTools>> {
    lane(servers, resolver, ApprovalPolicy::Bypass, None)
}

pub(crate) fn resolver(vars: &[(&str, &str)]) -> MapSecretResolver {
    MapSecretResolver::new(
        vars.iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    )
    .with_key_store(Arc::new(saya_config::MemoryKeyStore::new()))
}

/// The reports of a client composed from `servers`, joined.
pub(crate) fn reports(client: &McpTools) -> String {
    client.reports().join("\n")
}
