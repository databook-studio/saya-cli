//! `saya mcp login <server>` and `saya mcp logout <server>`: the command
//! surface over [`super::login`].

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use saya_config::{KeyStore, McpTransport, ResolvedMcpServers, SecretResolver};

use super::login::{LoginContext, logout, run_login};
use super::open::Opener;

/// How long the browser is given to finish a sign-in.
pub(crate) const LOGIN_WAIT: Duration = Duration::from_secs(300);

/// What a command reports: the text, and the exit code.
pub(crate) type Outcome = Result<(), String>;

fn remote<'a>(
    servers: &'a ResolvedMcpServers,
    name: &str,
) -> Result<&'a saya_config::RemoteMcpServer, String> {
    let server = servers
        .servers
        .iter()
        .find(|server| server.name() == name)
        .ok_or_else(|| format!("no [mcp_servers.{name}] is configured"))?;
    match server.transport() {
        McpTransport::Remote(remote) if remote.oauth() => Ok(remote),
        McpTransport::Remote(_) => Err(format!(
            "mcp server {name:?} does not sign in: add `auth = \"oauth\"` to [mcp_servers.{name}]"
        )),
        McpTransport::Stdio(_) => Err(format!(
            "mcp server {name:?} runs a local program and has nothing to sign in to"
        )),
    }
}

/// Signs in to `name`.
pub(crate) async fn login(
    servers: &ResolvedMcpServers,
    name: &str,
    resolver: &dyn SecretResolver,
    opener: &dyn Opener,
    wait: Duration,
    out: &mut dyn Write,
) -> Outcome {
    let remote = remote(servers, name)?;
    let context = LoginContext {
        resolver,
        opener,
        wait,
    };
    run_login(name, remote, &context, out)
        .await
        .map_err(|error| format!("sign-in to {name:?} failed: {error}"))
}

/// Forgets `name`'s sign-in.
pub(crate) fn sign_out(
    servers: &ResolvedMcpServers,
    name: &str,
    keys: Arc<dyn KeyStore>,
    out: &mut dyn Write,
) -> Outcome {
    remote(servers, name)?;
    let found =
        logout(name, keys).map_err(|error| format!("sign-out of {name:?} failed: {error}"))?;
    let _ = writeln!(
        out,
        "{}",
        if found {
            format!("Signed out of {name}.")
        } else {
            format!("There was no stored sign-in for {name}.")
        }
    );
    Ok(())
}
