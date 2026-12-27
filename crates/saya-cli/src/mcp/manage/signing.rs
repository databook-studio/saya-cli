//! Which saved server a host may sign in to or out of: one of the person's own,
//! that uses sign-in, and, for signing in, the one they were shown. And whose
//! sign-in goes when a server is removed, moved or no longer signs in.

use std::sync::Arc;

use saya_config::{KeyStore, McpTransport, ResolvedMcpServer};

use super::view::{Unknown, chosen_for_test, layer_of, planned};
use super::{Refusal, invalid};
use crate::config::runtime::RuntimeConfig;
use crate::mcp::oauth;

/// The name is not repeated: it may be anything.
fn no_such() -> Refusal {
    invalid("no MCP server with that name")
}

fn own(runtime: &RuntimeConfig, name: &str) -> Result<(), Refusal> {
    let servers = &runtime.resolved.mcp_servers;
    if !servers.servers.iter().any(|server| server.name() == name) {
        return Err(no_such());
    }
    if layer_of(runtime, name) == "project" {
        return Err(Refusal::Refused(
            "this server is set by the folder's own settings file, so it is not signed in to \
             from here"
                .to_owned(),
        ));
    }
    oauth::signs_in(servers, name)
        .map(|_| ())
        .map_err(Refusal::Refused)
}

/// The server `name`, if it may be signed in to, being still what `shown` stated.
pub(crate) fn to_sign_in(
    runtime: &RuntimeConfig,
    name: &str,
    shown: &str,
) -> Result<ResolvedMcpServer, Refusal> {
    match chosen_for_test(runtime, None, name, Some(shown)) {
        Ok(server) => own(runtime, name).map(|()| server),
        Err(Unknown::Changed) => Err(Refusal::Refused(
            "digest is not the one of this server's statement: list it again".to_owned(),
        )),
        Err(Unknown::NoSuchServer | Unknown::Planned(_)) => Err(no_such()),
    }
}

/// Whether the configuration still has `server` as it was signed in to.
pub(crate) fn still_has(runtime: &RuntimeConfig, server: &ResolvedMcpServer) -> bool {
    runtime.resolved.mcp_servers.servers.contains(server)
}

/// Whether `name` may be signed out of.
pub(crate) fn to_sign_out(runtime: &RuntimeConfig, name: &str) -> Result<(), Refusal> {
    own(runtime, name)
}

fn signs_in_at(server: &ResolvedMcpServer) -> Option<&str> {
    match server.transport() {
        McpTransport::Remote(remote) if remote.oauth() => Some(remote.url()),
        _ => None,
    }
}

/// The person's servers that would no longer sign in where they do now, once
/// their file reads `content`.
pub(crate) fn leaving_sign_in(runtime: &RuntimeConfig, content: &str) -> Vec<String> {
    // A file that does not read is not written, so nothing leaves.
    let Ok(after) = planned(content) else {
        return Vec::new();
    };
    let stays = |now: &ResolvedMcpServer| {
        after
            .iter()
            .any(|then| then.name() == now.name() && signs_in_at(then) == signs_in_at(now))
    };
    let servers = runtime.resolved.mcp_servers.servers.iter();
    servers
        .filter(|server| signs_in_at(server).is_some() && !stays(server))
        .filter(|server| layer_of(runtime, server.name()) == "user")
        .map(|server| server.name().to_owned())
        .collect()
}

/// The servers whose sign-in was forgotten, and those whose could not be.
#[derive(Debug, Default)]
pub(crate) struct Forgotten {
    pub(crate) names: Vec<String>,
    pub(crate) left: Vec<String>,
}

/// Forgets the sign-ins of `names`. May block on the key store.
pub(crate) fn forget(names: &[String], keys: &Arc<dyn KeyStore>) -> Forgotten {
    let mut done = Forgotten::default();
    for name in names {
        match oauth::logout(name, Arc::clone(keys)) {
            Ok(true) => done.names.push(name.clone()),
            Ok(false) => {}
            Err(_) => done.left.push(name.clone()),
        }
    }
    done
}
