//! `saya mcp login <server>` and `saya mcp logout <server>`: the command
//! surface over [`super::login`].

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use saya_config::{KeyStore, McpTransport, ResolvedMcpServer, ResolvedMcpServers, SecretResolver};

use super::AuthError;
use super::attempt::Attempt;
use super::login::{
    Found, LoginContext, logout, look_up, remote, resolve_client_secret, run_login,
};
use super::open::Opener;

/// How long the browser is given to finish a sign-in.
pub(crate) const LOGIN_WAIT: Duration = Duration::from_secs(300);

/// What a command reports: the text, and the exit code.
pub(crate) type Outcome = Result<(), String>;

/// The remote server called `name`, or why it cannot be signed in to.
pub(crate) fn signs_in<'a>(
    servers: &'a ResolvedMcpServers,
    name: &str,
) -> Result<&'a ResolvedMcpServer, String> {
    let server = servers
        .servers
        .iter()
        .find(|server| server.name() == name)
        .ok_or_else(|| format!("no [mcp_servers.{name}] is configured"))?;
    match server.transport() {
        McpTransport::Remote(remote) if remote.oauth() => Ok(server),
        McpTransport::Remote(_) => Err(format!(
            "mcp server {name:?} does not sign in: add `auth = \"oauth\"` to [mcp_servers.{name}]"
        )),
        McpTransport::Stdio(_) => Err(format!(
            "mcp server {name:?} runs a local program and has nothing to sign in to"
        )),
    }
}

/// What a sign-in from the terminal is run with.
pub(crate) struct Terminal<'a> {
    pub(crate) resolver: &'a dyn SecretResolver,
    pub(crate) opener: &'a dyn Opener,
    /// How long the browser is waited for.
    pub(crate) wait: Duration,
    /// Whether to go on, once hosts other than the server's own were told.
    pub(crate) goes_on: &'a dyn Fn() -> bool,
    /// Whether the configuration, read again, still has this very server.
    pub(crate) still: &'a dyn Fn(&ResolvedMcpServer) -> bool,
}

/// Signs in to `name` from the terminal, where only the process ending ends it.
pub(crate) async fn login(
    servers: &ResolvedMcpServers,
    name: &str,
    terminal: &Terminal<'_>,
    out: &mut dyn Write,
) -> Outcome {
    let done = async {
        let server = signs_in(servers, name).map_err(Failure::of_words)?;
        let failed = |error| Failure::of(name, &error);
        let secret = remote(server)
            .and_then(|stated| resolve_client_secret(name, stated, terminal.resolver))
            .map_err(failed)?;
        let found = look_up(server).await.map_err(failed)?;
        if !found.places().one_host() {
            for line in found.places().words() {
                let _ = writeln!(out, "{line}");
            }
            let _ = out.flush();
            if !(terminal.goes_on)() {
                return Err(failed(AuthError::Stopped));
            }
        }
        let context = LoginContext {
            resolver: terminal.resolver,
            opener: terminal.opener,
            wait: terminal.wait,
            attempt: &Attempt::default(),
            still: terminal.still,
        };
        run_login(found, secret, &context, out)
            .await
            .map_err(failed)
    };
    done.await.map_err(|failure| failure.words)
}

/// Why a sign-in failed, and whether a client id has to be configured first.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) words: String,
    pub(crate) needs_client: bool,
    /// Whether it ran out of time.
    pub(super) timed_out: bool,
}

impl Failure {
    pub(super) fn of_words(words: String) -> Self {
        Self {
            words,
            needs_client: false,
            timed_out: false,
        }
    }

    pub(super) fn of(name: &str, error: &AuthError) -> Self {
        Self {
            words: format!("sign-in to {name:?} failed: {error}"),
            needs_client: matches!(error, AuthError::NoClient),
            timed_out: matches!(error, AuthError::TimedOut),
        }
    }
}

/// The sign-in where `found` says, for a surface that asked in between.
pub(super) async fn sign_in(found: Found, context: &LoginContext<'_>) -> Result<(), Failure> {
    let name = found.server().name().to_owned();
    let secret = remote(found.server())
        .and_then(|stated| resolve_client_secret(&name, stated, context.resolver));
    let done = match secret {
        Ok(secret) => run_login(found, secret, context, &mut std::io::sink()).await,
        Err(error) => Err(error),
    };
    done.map_err(|error| Failure::of(&name, &error))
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
