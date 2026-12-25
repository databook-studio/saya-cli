//! `saya mcp list`: the configured servers and, for each remote server that
//! signs in, whether it is signed in; then the layer that states it and the
//! program or address. No token is printed, and of an address only the scheme,
//! host and port: the rest may carry a credential.

use std::sync::Arc;

use saya_config::{KeyStore, McpTransport, ResolvedMcpServer, ResolvedMcpServers};
use serde_json::json;

use super::oauth::{SignIn, sign_in_status};
use crate::cli::FormatArg;
use crate::mcp::statement::{Parts, statement};

/// One row: the name, the kind of server, and the sign-in when there is one.
struct Row<'a> {
    name: &'a str,
    kind: &'static str,
    sign_in: Option<SignIn>,
    layer: &'static str,
    /// The program's words, or the address's origin.
    target: String,
}

fn target(server: &ResolvedMcpServer) -> String {
    if let McpTransport::Remote(remote) = server.transport() {
        return url::Url::parse(remote.url())
            .map(|url| url.origin().ascii_serialization())
            .unwrap_or_default();
    }
    let folder = std::env::current_dir().unwrap_or_default();
    let parts = Parts::of_resolved(server);
    super::terminal::target(&statement(server.name(), &parts, &folder, None))
}

fn rows<'a>(
    servers: &'a ResolvedMcpServers,
    keys: &Arc<dyn KeyStore>,
    layer: &dyn Fn(&str) -> &'static str,
) -> Vec<Row<'a>> {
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
                layer: layer(server.name()),
                target: target(server),
            }
        })
        .collect()
}

/// The listing in `format`. Text is one aligned line per server.
pub(crate) fn render(
    servers: &ResolvedMcpServers,
    keys: Arc<dyn KeyStore>,
    format: FormatArg,
    layer: &dyn Fn(&str) -> &'static str,
) -> String {
    let rows = rows(servers, &keys, layer);
    let record = |row: &Row<'_>| {
        json!({
            "name": row.name,
            "transport": row.kind,
            "sign_in": row.sign_in.map_or("none", SignIn::code),
            "layer": row.layer,
            "target": row.target,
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
            let state = |row: &Row<'_>| row.sign_in.map_or("no sign-in", SignIn::label);
            let states = rows.iter().map(|row| state(row).len()).max().unwrap_or(0);
            rows.iter()
                .map(|row| {
                    format!(
                        "{:<width$}  {:<6}  {:<states$}  {}  {}\n",
                        row.name,
                        row.kind,
                        state(row),
                        row.layer,
                        row.target
                    )
                })
                .collect()
        }
    }
}
