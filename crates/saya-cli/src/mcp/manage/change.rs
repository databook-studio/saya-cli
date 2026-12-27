//! What a requested change to a server may say.

use std::collections::BTreeMap;

use saya_types::SecretRef;

use super::{Refusal, invalid};
use crate::config::runtime::RuntimeConfig;
use crate::mcp::statement::{own_key, reads_as_key};
use crate::render::one_line;
use crate::setup::user_mcp::{McpChange, Reach};

/// Where a key is to be read from: a stored key's name, or a variable's.
#[derive(Debug, Clone)]
pub(crate) enum KeySource {
    Keyring(String),
    Env(String),
}

/// One variable's or header's key, and whether the person chose a key that is
/// not this server's own.
#[derive(Debug, Clone)]
pub(crate) struct Given {
    pub(crate) source: KeySource,
    pub(crate) chosen: bool,
}

/// How a server is wanted to be reached.
#[derive(Debug, Clone)]
pub(crate) enum WantedReach {
    Program {
        command: String,
        args: Vec<String>,
        env: Vec<(String, Given)>,
    },
    Web {
        url: String,
        headers: Vec<(String, Given)>,
        /// Whether it signs in; `None` where the request does not say.
        sign_in: Option<bool>,
    },
}

/// One server to set, or to remove for `None`, as asked for.
#[derive(Debug, Clone)]
pub(crate) struct Wanted {
    pub(crate) name: String,
    pub(crate) reach: Option<WantedReach>,
}

/// A word of a command: nothing that would not show, and nothing that reads as
/// a key, since it would sit in the file and in process listings.
fn word(what: &str, text: &str) -> Result<String, Refusal> {
    if text.chars().any(char::is_control)
        || crate::agent::tools::shell_policy::sanitise_prompt_text(text) != text
    {
        return Err(invalid(format!(
            "{what} holds a line break or a character that cannot be shown"
        )));
    }
    if reads_as_key(text) {
        return Err(invalid(format!(
            "{what} reads as a key: store it and name it in env or headers instead"
        )));
    }
    Ok(text.to_owned())
}

/// One variable's or header's reference. Anything but a key stored for this
/// server has to be marked as the person's choice.
fn reference(server: &str, name: &str, given: &Given) -> Result<SecretRef, Refusal> {
    let reference = match &given.source {
        KeySource::Keyring(keyring) => {
            saya_config::validate_new_key_name(keyring).map_err(|_| {
                invalid("a key name is 1 to 64 characters of letters, digits, '_', '.' or '-'")
            })?;
            SecretRef::Keyring {
                keyring: keyring.clone(),
            }
        }
        KeySource::Env(variable) => {
            let plain = variable.len() <= 64
                && variable
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !plain {
                return Err(invalid("env must name an environment variable"));
            }
            SecretRef::Env {
                env: variable.clone(),
            }
        }
    };
    if !own_key(server, &reference) && !given.chosen {
        return Err(Refusal::KeyNotOwn {
            server: server.to_owned(),
            name: one_line(name),
        });
    }
    Ok(reference)
}

fn variable_name(name: &str) -> Result<(), String> {
    saya_config::check_mcp_env_name(name).map_err(|why| format!("env names {why}"))
}

fn header_name(name: &str) -> Result<(), String> {
    saya_config::check_mcp_header_name(name)
}

fn references(
    server: &str,
    check: fn(&str) -> Result<(), String>,
    given: &[(String, Given)],
) -> Result<BTreeMap<String, SecretRef>, Refusal> {
    given
        .iter()
        .map(|(name, value)| {
            let name = word("an env or header name", name)?;
            check(&name).map_err(invalid)?;
            Ok((name.clone(), reference(server, &name, value)?))
        })
        .collect()
}

fn address(value: &str) -> Result<String, Refusal> {
    let url = word("url", value)?;
    saya_config::check_mcp_url(&url).map_err(|why| invalid(format!("url {why}")))?;
    if url.contains('?') {
        return Err(invalid("url must not carry a query: put keys in headers"));
    }
    Ok(url)
}

/// The change `wanted` asks for, when what it says is allowed.
pub(crate) fn validated(wanted: &Wanted) -> Result<McpChange, Refusal> {
    let name = wanted.name.as_str();
    if !saya_config::is_valid_server_name(name) {
        return Err(invalid(
            "That name cannot be used. Use up to 32 lowercase letters, digits, \"-\" or \"_\", \
             without two underscores in a row.",
        ));
    }
    let reach = match &wanted.reach {
        None => None,
        Some(WantedReach::Web {
            url,
            headers,
            sign_in,
        }) => Some(Reach::Web {
            url: address(url)?,
            headers: references(name, header_name, headers)?,
            sign_in: *sign_in,
        }),
        Some(WantedReach::Program { command, args, env }) => {
            let args = args
                .iter()
                .map(|arg| word("an argument", arg))
                .collect::<Result<_, _>>()?;
            Some(Reach::Program {
                command: word("command", command)?,
                args,
                env: references(name, variable_name, env)?,
            })
        }
    };
    Ok(McpChange {
        name: name.to_owned(),
        reach,
    })
}

/// Refuses changes that name a server twice, or one a stronger layer than the
/// user's file states.
pub(crate) fn permitted(runtime: &RuntimeConfig, changes: &[McpChange]) -> Result<(), Refusal> {
    for (at, change) in changes.iter().enumerate() {
        if changes[..at].iter().any(|other| other.name == change.name) {
            return Err(invalid("mcp names one server twice"));
        }
        let (layer, editable) = super::view::decided_by(runtime, &change.name);
        if !editable {
            return Err(Refusal::Refused(format!(
                "mcp_servers.{} is set by the {layer} layer; change it there",
                change.name
            )));
        }
    }
    Ok(())
}
