//! `saya mcp login <server>` and `saya mcp logout <server>`: the command
//! surface over [`super::login`].

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use saya_config::{KeyStore, McpTransport, ResolvedMcpServers, SecretResolver};

use super::AuthError;
use super::attempt::Attempt;
use super::login::{LoginContext, logout, run_login};
use super::open::Opener;

/// How long the browser is given to finish a sign-in.
pub(crate) const LOGIN_WAIT: Duration = Duration::from_secs(300);

/// What a command reports: the text, and the exit code.
pub(crate) type Outcome = Result<(), String>;

/// The remote server called `name`, or why it cannot be signed in to.
pub(crate) fn signs_in<'a>(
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

/// Signs in to `name` from the terminal, where only the process ending ends it.
pub(crate) async fn login(
    servers: &ResolvedMcpServers,
    name: &str,
    resolver: &dyn SecretResolver,
    opener: &dyn Opener,
    wait: Duration,
    out: &mut dyn Write,
) -> Outcome {
    let context = LoginContext {
        resolver,
        opener,
        wait,
        attempt: &Attempt::default(),
    };
    let done = sign_in(servers, name, &context, out).await;
    done.map_err(|failure| failure.words)
}

/// Why a sign-in failed, and whether a client id has to be configured first.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) words: String,
    pub(crate) needs_client: bool,
}

/// The one sign-in, for every surface.
pub(super) async fn sign_in(
    servers: &ResolvedMcpServers,
    name: &str,
    context: &LoginContext<'_>,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let remote = signs_in(servers, name).map_err(|words| Failure {
        words,
        needs_client: false,
    })?;
    run_login(name, remote, context, out)
        .await
        .map_err(|error| Failure {
            words: format!("sign-in to {name:?} failed: {error}"),
            needs_client: matches!(error, AuthError::NoClient),
        })
}

/// Forgets `name`'s sign-in. Returns whether there was one.
pub(crate) fn sign_out(
    servers: &ResolvedMcpServers,
    name: &str,
    keys: Arc<dyn KeyStore>,
    out: &mut dyn Write,
) -> Result<bool, String> {
    signs_in(servers, name)?;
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
    Ok(found)
}
