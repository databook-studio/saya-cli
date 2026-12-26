//! The terminal's words read into a typed request, and the shared refusals
//! said the terminal's way.

use clap::Args;

use crate::mcp::client::{Failed, Needs};
use crate::mcp::manage::{Given, KeySource, Refusal, Unknown, Wanted, WantedReach};

#[derive(Debug, Clone, Args)]
pub struct Add {
    /// The server's name: lowercase letters, digits, `_` or `-`.
    #[arg(value_name = "NAME")]
    pub(crate) name: String,
    /// A web server's address (https; http only on this computer).
    #[arg(long, value_name = "URL", conflicts_with_all = ["command", "env"])]
    pub(crate) url: Option<String>,
    /// A variable the program is handed: `NAME=keyring:<key>` or
    /// `NAME=env:<VARIABLE>`, never a value.
    #[arg(long, value_name = "NAME=REF")]
    pub(crate) env: Vec<String>,
    /// A header the web server is sent, in the same forms.
    #[arg(long, value_name = "NAME=REF", requires = "url")]
    pub(crate) header: Vec<String>,
    /// The web server signs you in with the browser: after saving, run
    /// `saya mcp login <NAME>`.
    #[arg(long, requires = "url", conflicts_with = "test")]
    pub(crate) sign_in: bool,
    /// Stop signing in to the web server. Without either, a changed server
    /// keeps what it had.
    #[arg(long, requires = "url", conflicts_with = "sign_in")]
    pub(crate) no_sign_in: bool,
    /// Give this variable or header a key that is not the server's own.
    #[arg(long = "allow-key", value_name = "NAME")]
    pub(crate) allow_key: Vec<String>,
    /// Change a server that is already configured.
    #[arg(long)]
    pub(crate) replace: bool,
    /// Test the server before saving it.
    #[arg(long)]
    pub(crate) test: bool,
    /// Save without asking; the statement is still shown.
    #[arg(long, short = 'y')]
    pub(crate) yes: bool,
    /// The program and its arguments, after `--`.
    #[arg(last = true, value_name = "COMMAND")]
    pub(crate) command: Vec<String>,
}

/// One `NAME=<ref>`. What was typed is never repeated: it may be the key.
fn key(server: &str, typed: &str, allowed: &[String]) -> Result<(String, Given), String> {
    let Some((name, reference)) = typed.split_once('=') else {
        return Err("--env and --header take NAME=keyring:<key> or NAME=env:<VARIABLE>".to_owned());
    };
    let source = match reference.split_once(':') {
        Some(("keyring", key)) if !key.is_empty() => KeySource::Keyring(key.to_owned()),
        Some(("env", variable)) if !variable.is_empty() => KeySource::Env(variable.to_owned()),
        _ => {
            let shown = crate::render::one_line(name);
            return Err(format!(
                "{shown} takes keyring:<key> or env:<VARIABLE>, never a value. Store the key \
                 with `saya config key set mcp.{server}.<name>`, then pass \
                 {shown}=keyring:mcp.{server}.<name>"
            ));
        }
    };
    let chosen = allowed.iter().any(|one| one == name);
    Ok((name.to_owned(), Given { source, chosen }))
}

impl Add {
    pub(super) fn wanted(&self) -> Result<Wanted, String> {
        let keys = |typed: &[String]| {
            typed
                .iter()
                .map(|one| key(&self.name, one, &self.allow_key))
                .collect::<Result<Vec<_>, _>>()
        };
        let (env, headers) = (keys(&self.env)?, keys(&self.header)?);
        let named: Vec<&str> = env
            .iter()
            .chain(&headers)
            .map(|(name, _)| name.as_str())
            .collect();
        if let Some(extra) = self
            .allow_key
            .iter()
            .find(|one| !named.contains(&one.as_str()))
        {
            let extra = crate::render::one_line(extra);
            return Err(format!(
                "--allow-key {extra} names no variable or header given"
            ));
        }
        let reach = match (&self.url, self.command.split_first()) {
            (Some(url), _) => WantedReach::Web {
                url: url.clone(),
                headers,
                sign_in: match (self.sign_in, self.no_sign_in) {
                    (true, _) => Some(true),
                    (_, true) => Some(false),
                    _ => None,
                },
            },
            (None, Some((command, args))) => WantedReach::Program {
                command: command.clone(),
                args: args.to_vec(),
                env,
            },
            (None, None) => {
                return Err("give --url <https>, or -- <command> [args...]".to_owned());
            }
        };
        Ok(Wanted {
            name: self.name.clone(),
            reach: Some(reach),
        })
    }
}

pub(super) fn refused(why: Refusal) -> String {
    match why {
        Refusal::Invalid(words) | Refusal::Refused(words) => words,
        Refusal::KeyNotOwn { server, name } => format!(
            "{name} would give {server} a key not stored for it (stored ones are named \
             mcp.{server}.*): pass --allow-key {name} if you mean that; --yes does not"
        ),
    }
}

pub(super) fn unknown(why: Unknown) -> String {
    match why {
        Unknown::Planned(why) => crate::render::one_line(&why),
        Unknown::NoSuchServer => "no MCP server with that name".to_owned(),
        Unknown::Changed => "the server changed since it was shown; run this again".to_owned(),
    }
}

/// Said while a server starts: how long that may take, and why.
pub(super) fn patience(server: &saya_config::ResolvedMcpServer) -> String {
    let limit = crate::mcp::manage::TEST_LIMIT;
    let time = server.clone().starting_within(limit).startup_timeout();
    let time = crate::mcp::client::said_time(time);
    match server.transport() {
        saya_config::McpTransport::Stdio(_) => format!(
            "Starting it. The first start may download something, so this waits up to {time} \
             (Ctrl-C stops it).\n"
        ),
        saya_config::McpTransport::Remote(_) => {
            format!("Asking it for its tools; this waits up to {time} (Ctrl-C stops it).\n")
        }
    }
}

/// A failed test, with what to do about it here.
pub(super) fn failed(name: &str, why: Failed) -> String {
    let next = match why.needs {
        Some(Needs::SignIn) if !why.signs_in => format!(
            "\nSet it to sign in with `saya mcp add {name} --url <URL> --sign-in --replace`, then \
             run `saya mcp login {name}`."
        ),
        Some(Needs::Key) => "\nName a key for it with --header.".to_owned(),
        _ if why.timed_out => "\nRun this again: what a first start downloaded may be there by \
             then. A server that always needs longer can state `startup_timeout_ms`."
            .to_owned(),
        _ => String::new(),
    };
    format!("{}{next}", why.words)
}
