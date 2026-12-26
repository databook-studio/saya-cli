//! The user config's `[mcp_servers]` entries, as a host asks to change them:
//! add or replace one server's way of being reached, or remove it. Settings a
//! host does not send (timeouts, whether it signs in) are kept. Pure: writes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use saya_config::{ConfigFile, McpAuthFile, McpServerFile};
use saya_types::SecretRef;

use super::toml_entry::rewrite;
use super::user_ai::{ProfileChange, UserAiPlan};
use super::{SetupError, plan};

/// How a server is to be reached from now on.
pub(crate) enum Reach {
    Program {
        command: String,
        args: Vec<String>,
        env: BTreeMap<String, SecretRef>,
    },
    Web {
        url: String,
        headers: BTreeMap<String, SecretRef>,
        /// Whether it signs in; `None` keeps what the entry says.
        sign_in: Option<bool>,
    },
}

/// One server to set, or to remove for `None`.
pub(crate) struct McpChange {
    pub(crate) name: String,
    pub(crate) reach: Option<Reach>,
}

fn unsafe_edit(why: impl std::fmt::Display) -> SetupError {
    SetupError::InvalidResult(format!(
        "config.toml could not be edited safely ({why}); edit its [mcp_servers] table by hand"
    ))
}

fn servers(content: &str) -> Result<BTreeMap<String, McpServerFile>, SetupError> {
    ConfigFile::from_toml(content)
        .map(|file| file.mcp_servers.servers)
        .map_err(unsafe_edit)
}

/// The new entry: what is sent replaces how the server is reached; the rest is
/// kept. A client secret belongs to the address it was set up for.
fn merged(before: Option<&McpServerFile>, reach: &Reach) -> McpServerFile {
    let mut entry = before.cloned().unwrap_or_default();
    match reach {
        Reach::Program { command, args, env } => McpServerFile {
            command: Some(command.clone()),
            args: args.clone(),
            env: env.clone(),
            startup_timeout_ms: entry.startup_timeout_ms,
            call_timeout_ms: entry.call_timeout_ms,
            ..McpServerFile::default()
        },
        Reach::Web {
            url,
            headers,
            sign_in,
        } => {
            match sign_in {
                Some(true) => entry.auth = Some(McpAuthFile::Oauth),
                Some(false) => {
                    entry.auth = None;
                    entry.oauth_client_id = None;
                    entry.oauth_client_secret = None;
                }
                None => {}
            }
            if entry.url.as_deref() != Some(url.as_str()) {
                entry.oauth_client_id = None;
                entry.oauth_client_secret = None;
            }
            entry.command = None;
            entry.args = Vec::new();
            entry.env = BTreeMap::new();
            entry.url = Some(url.clone());
            entry.headers = headers.clone();
            entry
        }
    }
}

/// A sign-in sends the `Authorization` header itself.
fn sent_twice(entry: &McpServerFile) -> bool {
    let by_hand = |name: &String| name.eq_ignore_ascii_case("authorization");
    entry.auth.is_some() && entry.headers.keys().any(by_hand)
}

fn quoted(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

fn reference(value: &SecretRef) -> String {
    match value {
        SecretRef::Env { env } => format!("{{ env = {} }}", quoted(env)),
        SecretRef::Keyring { keyring } => format!("{{ keyring = {} }}", quoted(keyring)),
        SecretRef::File { file } => format!("{{ file = {} }}", quoted(file)),
    }
}

fn references(map: &BTreeMap<String, SecretRef>) -> String {
    let pairs: Vec<String> = map
        .iter()
        .map(|(key, value)| {
            let bare = key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            let key = if bare { key.clone() } else { quoted(key) };
            format!("{key} = {}", reference(value))
        })
        .collect();
    format!("{{ {} }}", pairs.join(", "))
}

/// The entry's header and lines.
fn block(name: &str, entry: &McpServerFile) -> String {
    let mut lines = vec![format!("[mcp_servers.{name}]")];
    let mut set = |key: &str, value: String| lines.push(format!("{key} = {value}"));
    if let Some(command) = &entry.command {
        set("command", quoted(command));
    }
    if !entry.args.is_empty() {
        let args: Vec<String> = entry.args.iter().map(|arg| quoted(arg)).collect();
        set("args", format!("[{}]", args.join(", ")));
    }
    if !entry.env.is_empty() {
        set("env", references(&entry.env));
    }
    if let Some(url) = &entry.url {
        set("url", quoted(url));
    }
    if !entry.headers.is_empty() {
        set("headers", references(&entry.headers));
    }
    if matches!(entry.auth, Some(McpAuthFile::Oauth)) {
        set("auth", quoted("oauth"));
    }
    if let Some(id) = &entry.oauth_client_id {
        set("oauth_client_id", quoted(id));
    }
    if let Some(secret) = &entry.oauth_client_secret {
        set("oauth_client_secret", reference(secret));
    }
    if let Some(ms) = entry.startup_timeout_ms {
        set("startup_timeout_ms", ms.to_string());
    }
    if let Some(ms) = entry.call_timeout_ms {
        set("call_timeout_ms", ms.to_string());
    }
    lines.push(String::new());
    lines.join("\n")
}

fn keyrings(entry: &McpServerFile) -> impl Iterator<Item = &str> {
    entry
        .env
        .values()
        .chain(entry.headers.values())
        .chain(entry.oauth_client_secret.iter())
        .filter_map(|reference| match reference {
            SecretRef::Keyring { keyring } => Some(keyring.as_str()),
            _ => None,
        })
}

/// One line for a change row. The full statement travels beside the rows.
fn summary(entry: &McpServerFile) -> String {
    match (&entry.url, &entry.command) {
        (Some(url), _) => format!(
            "web server at {}",
            super::user_web_search::shown_endpoint(url)
        ),
        (None, command) => {
            let words = std::iter::once(command.as_deref().unwrap_or(""))
                .chain(entry.args.iter().map(String::as_str))
                .map(|word| {
                    if crate::mcp::statement::reads_as_key(word) {
                        "(hidden)"
                    } else {
                        word
                    }
                });
            let line = words.collect::<Vec<_>>().join(" ");
            crate::agent::tools::shell_policy::sanitise_prompt_text(&format!("program {line}"))
        }
    }
}

/// Applies `changes` to `planned`'s content, with a change row per server that
/// moves. Returns the stored keys of those servers that nothing names any more.
pub(crate) fn apply(
    dir: &Path,
    planned: &mut UserAiPlan,
    changes: &[McpChange],
) -> Result<Vec<String>, SetupError> {
    let mut dropped = BTreeSet::new();
    for change in changes {
        let name = change.name.as_str();
        let before = servers(&planned.content)?.remove(name);
        let after = change
            .reach
            .as_ref()
            .map(|reach| merged(before.as_ref(), reach));
        if before.is_none() && after.is_none() {
            return Err(SetupError::InvalidResult(format!(
                "config.toml has no MCP server named {name}"
            )));
        }
        if before == after {
            continue;
        }
        if after.as_ref().is_some_and(sent_twice) {
            return Err(SetupError::InvalidResult(format!(
                "{name} signs in, so it cannot also be sent an Authorization header: leave one of \
                 the two out"
            )));
        }
        let block = after.as_ref().map(|entry| block(name, entry));
        planned.content = rewrite(&planned.content, "mcp_servers", name, block.as_deref())
            .map_err(unsafe_edit)?;
        let prefix = format!("mcp.{name}.");
        dropped.extend(
            before
                .iter()
                .flat_map(keyrings)
                .filter(|key| key.starts_with(&prefix))
                .map(str::to_owned),
        );
        planned.profile_changes.push(ProfileChange {
            path: format!("mcp_servers.{name}"),
            before: before.as_ref().map(summary),
            after: after.as_ref().map(summary),
        });
    }
    plan::validate_config_content(&planned.content, None, &plan::connections_seen(dir, &[])?)?;
    let left = servers(&planned.content)?;
    let used: BTreeSet<&str> = left.values().flat_map(keyrings).collect();
    Ok(dropped
        .into_iter()
        .filter(|key| !used.contains(key.as_str()))
        .collect())
}
