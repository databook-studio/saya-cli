//! `saya mcp login <server>` / `saya mcp logout <server>`: loading the
//! configuration, finding the server, and running the sign-in.
//!
//! Sign-in itself is [`super::oauth`]; this is only the adapter that reads the
//! user's resolved `[mcp_servers]` (never a project file's — the table is
//! protected, so a repository cannot name the server being signed in to) and
//! reports to the terminal.

use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use saya_config::KeyStore;

use crate::cli::{GlobalOptions, McpCommand};
use crate::config::{self, runtime::RuntimeConfig};

use super::oauth::{self, Opener, SystemOpener};

/// `saya mcp login`: the sign-in itself, saying what to do on `out`.
pub(crate) async fn sign_in(
    runtime: &RuntimeConfig,
    keys: &Arc<dyn KeyStore>,
    opener: &dyn Opener,
    server: &str,
    out: &mut dyn Write,
) -> Result<(), String> {
    let resolver = super::manage::resolver(runtime, keys);
    let servers = &runtime.resolved.mcp_servers;
    oauth::login(servers, server, &resolver, opener, oauth::LOGIN_WAIT, out).await
}

pub(crate) fn run(
    options: &GlobalOptions,
    command: &McpCommand,
) -> Result<i32, Box<dyn std::error::Error>> {
    if matches!(
        command,
        McpCommand::Add(_) | McpCommand::Remove { .. } | McpCommand::Test { .. }
    ) {
        return super::terminal::run(options, command);
    }
    let runtime = config::runtime::load(options, Path::new("."))?;
    let servers = &runtime.resolved.mcp_servers;
    let keys = saya_config::os_key_store();
    let mut out = std::io::stdout();
    match command {
        McpCommand::Login { server } => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(sign_in(&runtime, &keys, &SystemOpener, server, &mut out)),
        McpCommand::Logout { server } => {
            oauth::sign_out(servers, server, keys, &mut out).map(|_| ())
        }
        McpCommand::List => {
            let layer = |name: &str| super::manage::layer_of(&runtime, name);
            let listing = super::list::render(servers, keys, options.format, &layer);
            out.write_all(listing.as_bytes()).map_err(|e| e.to_string())
        }
        McpCommand::Add(_) | McpCommand::Remove { .. } | McpCommand::Test { .. } => {
            unreachable!("dispatched above")
        }
        #[cfg(feature = "databases")]
        McpCommand::Serve { .. } => unreachable!("`mcp serve` is dispatched on its own"),
    }
    .map(|()| 0)
    .map_err(Into::into)
}
