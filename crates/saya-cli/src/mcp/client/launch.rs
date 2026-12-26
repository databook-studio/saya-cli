//! Reaching one configured server: resolve what its entry references, build the
//! transport its shape calls for, and complete the handshake.
//!
//! Resolution happens here, at connect time and nowhere earlier, so a secret
//! reference is read exactly when a server is about to be given its value. A
//! reference that cannot be resolved fails the whole server: starting it
//! without a credential it asked for would run it in a state its configuration
//! never described.

use std::sync::Arc;

use saya_config::{
    McpTransport, RemoteMcpServer, ResolvedMcpServer, SecretResolver, StdioMcpServer,
};

use super::process::ServerProcess;
use super::remote::RemoteTransport;
use super::server::McpServer;
use super::stop::{Stop, watched};
use crate::mcp::oauth::SignInFlag;

/// Connects `server`, or says in one sentence why it could not be. `sign_in`
/// says, then and later, whether it waits for the person to sign in.
pub(super) fn connect(
    server: &ResolvedMcpServer,
    resolver: &dyn SecretResolver,
    sign_in: &SignInFlag,
) -> Result<McpServer, String> {
    connect_watched(server, resolver, None, sign_in)
}

/// [`connect`], for a server that may have to be stopped from outside.
pub(super) fn connect_watched(
    server: &ResolvedMcpServer,
    resolver: &dyn SecretResolver,
    stop: Option<&Arc<Stop>>,
    sign_in: &SignInFlag,
) -> Result<McpServer, String> {
    let named = |reason: String| format!("mcp server {:?}: {reason}", server.name());
    match server.transport() {
        McpTransport::Stdio(stdio) => {
            let env = resolve_env(stdio, resolver).map_err(named)?;
            let secrets = env.iter().map(|(_, value)| value.clone()).collect();
            if stop.is_some_and(|stop| stop.stopped()) {
                return Err(named("the test was stopped".to_owned()));
            }
            let process =
                ServerProcess::spawn(stdio.command(), stdio.args(), &env, stop).map_err(named)?;
            McpServer::connect(server, watched(Box::new(process), stop), secrets)
        }
        McpTransport::Remote(remote) => {
            let headers = resolve_headers(remote, resolver).map_err(named)?;
            let secrets = headers.iter().map(|(_, value)| value.clone()).collect();
            let transport = RemoteTransport::connect(server, remote, headers, resolver, sign_in)
                .map_err(named)?;
            McpServer::connect(server, watched(Box::new(transport), stop), secrets)
        }
    }
}

/// A stdio server's `env` references, resolved into the values the child is
/// handed, in name order.
fn resolve_env(
    server: &StdioMcpServer,
    resolver: &dyn SecretResolver,
) -> Result<Vec<(String, String)>, String> {
    let mut env = Vec::with_capacity(server.env().len());
    for (key, reference) in server.env() {
        let value = resolver
            .resolve(reference)
            .map_err(|error| format!("env {key} could not be resolved: {error}"))?;
        env.push((key.clone(), value.expose().to_owned()));
    }
    Ok(env)
}

/// A remote server's `headers` references, resolved. The error names the
/// header, never the value.
fn resolve_headers(
    server: &RemoteMcpServer,
    resolver: &dyn SecretResolver,
) -> Result<Vec<(String, String)>, String> {
    let mut headers = Vec::with_capacity(server.headers().len());
    for (name, reference) in server.headers() {
        let value = resolver
            .resolve(reference)
            .map_err(|error| format!("header {name} could not be resolved: {error}"))?;
        headers.push((name.clone(), value.expose().to_owned()));
    }
    Ok(headers)
}

/// The values `server` is handed, for scrubbing what comes back from it.
pub(super) fn values(server: &ResolvedMcpServer, resolver: &dyn SecretResolver) -> Vec<String> {
    let resolved = match server.transport() {
        McpTransport::Stdio(stdio) => resolve_env(stdio, resolver),
        McpTransport::Remote(remote) => resolve_headers(remote, resolver),
    };
    resolved
        .unwrap_or_default()
        .into_iter()
        .map(|(_, value)| value)
        .collect()
}
