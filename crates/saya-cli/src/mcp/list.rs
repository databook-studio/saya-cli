//! `saya mcp list`: the configured servers and, for each remote server that
//! signs in, whether it is signed in. Neither a URL nor a token is printed —
//! a URL may carry a credential, and the name is what every other command
//! takes.

use std::sync::Arc;

use saya_config::{KeyStore, McpTransport, ResolvedMcpServers};
use serde_json::json;

use super::oauth::{SignIn, sign_in_status};
use crate::cli::FormatArg;

/// One row: the name, the kind of server, and the sign-in when there is one.
struct Row<'a> {
    name: &'a str,
    kind: &'static str,
    sign_in: Option<SignIn>,
}

fn rows<'a>(servers: &'a ResolvedMcpServers, keys: &Arc<dyn KeyStore>) -> Vec<Row<'a>> {
    servers
        .servers
        .iter()
        .map(|server| {
            let (kind, sign_in) = match server.transport() {
                McpTransport::Stdio(_) => ("stdio", None),
                McpTransport::Remote(remote) if remote.oauth() => (
                    "remote",
                    Some(sign_in_status(
                        server.name(),
                        remote.url(),
                        Arc::clone(keys),
                    )),
                ),
                McpTransport::Remote(_) => ("remote", None),
            };
            Row {
                name: server.name(),
                kind,
                sign_in,
            }
        })
        .collect()
}

/// The listing in `format`. Text is one aligned line per server.
pub(crate) fn render(
    servers: &ResolvedMcpServers,
    keys: Arc<dyn KeyStore>,
    format: FormatArg,
) -> String {
    let rows = rows(servers, &keys);
    let record = |row: &Row<'_>| {
        json!({
            "name": row.name,
            "transport": row.kind,
            "sign_in": row.sign_in.map_or("none", SignIn::code),
        })
    };
    match format {
        FormatArg::Json => {
            let servers: Vec<_> = rows.iter().map(record).collect();
            format!("{}\n", json!({ "servers": servers }))
        }
        FormatArg::Ndjson => rows
            .iter()
            .map(|row| format!("{}\n", record(row)))
            .collect(),
        FormatArg::Text if rows.is_empty() => "No MCP servers are configured.\n".to_owned(),
        FormatArg::Text => {
            let width = rows.iter().map(|row| row.name.len()).max().unwrap_or(0);
            rows.iter()
                .map(|row| {
                    let state = row.sign_in.map_or("no sign-in", SignIn::label);
                    format!("{:<width$}  {:<6}  {state}\n", row.name, row.kind)
                })
                .collect()
        }
    }
}
