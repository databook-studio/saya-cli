//! `saya mcp login <server>` / `saya mcp logout <server>`: loading the
//! configuration, finding the server, and running the sign-in.
//!
//! Sign-in itself is [`super::oauth`]; this is only the adapter that reads the
//! user's resolved `[mcp_servers]` (never a project file's — the table is
//! protected, so a repository cannot name the server being signed in to) and
//! reports to the terminal.

use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;
use std::sync::Arc;

use saya_config::KeyStore;

use crate::cli::{GlobalOptions, McpCommand};
use crate::config::{self, runtime::RuntimeConfig};

use super::oauth::{self, Opener, SystemOpener};

/// What a sign-in at the terminal does outside of it. A test states its own.
pub(crate) struct Here<'a> {
    pub(crate) opener: &'a dyn Opener,
    /// Whether to go on, once hosts other than the server's own were told.
    pub(crate) goes_on: &'a dyn Fn() -> bool,
    /// The configuration as it is now.
    pub(crate) reload: &'a dyn Fn() -> Result<RuntimeConfig, String>,
}

/// `saya mcp login`: the sign-in itself, saying what to do on `out`.
pub(crate) async fn sign_in(
    runtime: &RuntimeConfig,
    keys: &Arc<dyn KeyStore>,
    here: &Here<'_>,
    server: &str,
    out: &mut dyn Write,
) -> Result<(), String> {
    let terminal = oauth::Terminal {
        resolver: &super::manage::resolver(runtime, keys),
        opener: here.opener,
        wait: oauth::LOGIN_WAIT,
        goes_on: here.goes_on,
        still: &|server| (here.reload)().is_ok_and(|now| super::manage::still_has(&now, server)),
    };
    oauth::login(&runtime.resolved.mcp_servers, server, &terminal, out).await
}

/// Leaves time to read before the browser covers the terminal. Where nobody can
/// press a key the sign-in goes on by itself.
fn waits_for_enter() -> bool {
    if !std::io::stdin().is_terminal() {
        return true;
    }
    eprint!("Press Enter to open your browser, or Ctrl-C to stop. ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    matches!(std::io::stdin().lock().read_line(&mut line), Ok(read) if read > 0)
}

/// Loads the configuration again without a word or a question. The provider
/// stays the one in use, which may have been asked for.
fn again(options: &GlobalOptions, runtime: &RuntimeConfig) -> Result<RuntimeConfig, String> {
    let mut options = options.clone();
    options.provider = Some(runtime.resolved.ai.provider.as_str().to_owned());
    config::reload::build_candidate(&config::reload::ReloadInputs::from_launch(&options))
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
            .block_on(async {
                let here = Here {
                    opener: &SystemOpener,
                    goes_on: &waits_for_enter,
                    reload: &|| again(options, &runtime),
                };
                sign_in(&runtime, &keys, &here, server, &mut out).await
            }),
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
