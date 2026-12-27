//! What one configured MCP server is, as a host shows it before anything
//! starts: the whole command or address, and which stored keys it is handed.
//! Built from configuration alone: nothing is started or contacted, and no key
//! value is ever part of it.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::Path;

use saya_config::{McpServerFile, McpTransport, ResolvedMcpServer, SecretResolver};
use saya_types::SecretRef;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::agent::tools::shell_policy::sanitise_prompt_text;
use crate::mcp::environment;
use crate::mcp::program::{Search, resolve};

#[cfg(test)]
#[path = "statement_tests.rs"]
mod tests;

/// The longest string a statement carries: the configuration's own ceiling,
/// applied again here because a project file's entry was never resolved.
const MAX_CHARS: usize = 4096;
const MAX_ITEMS: usize = 64;

/// The parts a statement is made of.
pub(crate) struct Parts<'a> {
    pub(crate) command: Option<&'a str>,
    pub(crate) args: &'a [String],
    pub(crate) env: &'a BTreeMap<String, SecretRef>,
    pub(crate) url: Option<&'a str>,
    pub(crate) headers: &'a BTreeMap<String, SecretRef>,
    pub(crate) sign_in: bool,
    pub(crate) client_secret: Option<&'a SecretRef>,
}

static NONE: BTreeMap<String, SecretRef> = BTreeMap::new();

impl<'a> Parts<'a> {
    pub(crate) fn of_file(entry: &'a McpServerFile) -> Self {
        Self {
            command: entry.command.as_deref(),
            args: &entry.args,
            env: &entry.env,
            url: entry.url.as_deref(),
            headers: &entry.headers,
            sign_in: entry.auth.is_some(),
            client_secret: entry.oauth_client_secret.as_ref(),
        }
    }

    pub(crate) fn of_resolved(server: &'a ResolvedMcpServer) -> Self {
        let mut parts = Self {
            command: None,
            args: &[],
            env: &NONE,
            url: None,
            headers: &NONE,
            sign_in: false,
            client_secret: None,
        };
        match server.transport() {
            McpTransport::Stdio(stdio) => {
                parts.command = Some(stdio.command());
                parts.args = stdio.args();
                parts.env = stdio.env();
            }
            McpTransport::Remote(remote) => {
                parts.url = Some(remote.url());
                parts.headers = remote.headers();
                parts.sign_in = remote.oauth();
                parts.client_secret = remote.oauth_client_secret();
            }
        }
        parts
    }
}

/// The text as shown, with a warning where it is not what it looks like.
struct Shown<'a>(&'a mut Vec<Value>);

impl Shown<'_> {
    fn text(&mut self, field: &str, text: &str) -> String {
        let cut: String = text.chars().take(MAX_CHARS).collect();
        // Line breaks and tabs are replaced too: a statement is read line by line.
        let clean = sanitise_prompt_text(&cut).replace(['\n', '\t'], "\u{fffd}");
        if clean != cut {
            self.0
                .push(json!({"field": field, "reason": "hidden-characters"}));
        }
        if cut.chars().any(|c| !c.is_ascii() && c.is_alphabetic()) {
            self.0
                .push(json!({"field": field, "reason": "non-ascii-letters"}));
        }
        clean
    }

    /// A word that reads as a key is not repeated, even from the user's file.
    fn word(&mut self, field: &str, text: &str) -> String {
        if reads_as_key(text) {
            self.0
                .push(json!({"field": field, "reason": "hidden-secret"}));
            return "(hidden: reads as a key)".to_owned();
        }
        self.text(field, text)
    }
}

/// Whether a command word or address holds what looks like a key.
pub(crate) fn reads_as_key(text: &str) -> bool {
    const PREFIXES: [&str; 7] = ["sk-", "sk_", "gsk_", "xai-", "AIza", "pk-", "ghp_"];
    let value = text.split_once('=').map_or(text, |(_, value)| value);
    saya_types::redact(text) != text || PREFIXES.iter().any(|p| value.starts_with(p))
}

fn key_row(
    server: &str,
    name: &str,
    reference: &SecretRef,
    shown: &mut Shown<'_>,
    resolver: Option<&dyn SecretResolver>,
) -> Value {
    let (from, key) = match reference {
        SecretRef::Env { env } => ("env", env.as_str()),
        SecretRef::Keyring { keyring } => ("keyring", keyring.as_str()),
        SecretRef::File { file } => ("file", file.as_str()),
    };
    let mut row = json!({
        "name": shown.text(name, name),
        "from": from,
        "key": shown.text(name, key),
        "ownKey": own_key(server, reference),
    });
    if let Some(resolver) = resolver {
        row["resolves"] = json!(resolver.resolve(reference).is_ok());
    }
    row
}

/// Whether `reference` is a key stored for this server and nothing else.
pub(crate) fn own_key(server: &str, reference: &SecretRef) -> bool {
    matches!(reference, SecretRef::Keyring { keyring }
        if keyring.strip_prefix("mcp.")
            .and_then(|rest| rest.strip_prefix(server))
            .is_some_and(|rest| rest.starts_with('.')))
}

/// How far an address reaches, as far as its own text says. A name is not
/// looked up, so it may still lead anywhere.
pub(crate) fn reach(url: &url::Url) -> &'static str {
    let host = url.host_str().unwrap_or("");
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let host = host.trim_end_matches('.');
    let local = |ip: IpAddr| match ip.to_canonical() {
        IpAddr::V4(ip) if ip.is_loopback() || ip.is_unspecified() => "this-computer",
        IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => "local-network",
        IpAddr::V4(ip) if ip.octets()[0] == 100 && (ip.octets()[1] & 0xc0) == 64 => "local-network",
        IpAddr::V6(ip) if ip.is_loopback() || ip.is_unspecified() => "this-computer",
        IpAddr::V6(ip) if ip.is_unique_local() || ip.is_unicast_link_local() => "local-network",
        _ => "internet",
    };
    match host.parse::<IpAddr>() {
        Ok(ip) => local(ip),
        Err(_) if host == "localhost" || host.ends_with(".localhost") => "this-computer",
        Err(_) if !host.contains('.') || host.ends_with(".local") => "local-network",
        Err(_) => "internet",
    }
}

/// The address with every query value hidden, its names kept.
fn shown_url(url: &url::Url) -> String {
    let mut shown = url.clone();
    let _ = shown.set_username("");
    let _ = shown.set_password(None);
    shown.set_fragment(None);
    if let Some(query) = url.query() {
        let names: Vec<String> = query
            .split('&')
            .map(|pair| match pair.split_once('=') {
                Some((name, _)) => format!("{name}=(hidden)"),
                None => "(hidden)".to_owned(),
            })
            .collect();
        shown.set_query(Some(&names.join("&")));
    }
    shown.to_string()
}

/// What a statement's digest covers: everything that decides what would run or
/// be contacted and which keys it would be handed.
pub(crate) fn digest(name: &str, parts: &Parts<'_>, folder: &Path) -> String {
    // And which file that is, with what its search path gains.
    let program = parts
        .command
        .map(|command| resolve(command, folder, &Search::of_process()));
    let stated = (
        program.map(|program| (program.found_at, program.adds)),
        name,
        parts.command,
        parts.args,
        parts.env,
        parts.url,
        parts.headers,
        parts.sign_in,
        parts.client_secret,
        folder,
    );
    format!("{:x}", Sha256::digest(format!("{stated:?}").as_bytes()))
}

/// The statement for server `name`, with a digest of what it states.
pub(crate) fn statement(
    name: &str,
    parts: &Parts<'_>,
    folder: &Path,
    resolver: Option<&dyn SecretResolver>,
) -> Value {
    let mut warnings = Vec::new();
    let mut shown = Shown(&mut warnings);
    let name_shown = shown.text("name", name);
    let mut row = json!({"name": name_shown});
    let rows = |map: &BTreeMap<String, SecretRef>, shown: &mut Shown<'_>| {
        map.iter()
            .take(MAX_ITEMS)
            .map(|(key, reference)| key_row(name, key, reference, shown, resolver))
            .collect::<Vec<_>>()
    };
    if let Some(url) = parts.url {
        row["kind"] = json!("web");
        match url::Url::parse(url) {
            Ok(parsed) => {
                row["url"] = json!(shown.text("url", &shown_url(&parsed)));
                row["reach"] = json!(reach(&parsed));
                row["encrypted"] = json!(parsed.scheme() == "https");
            }
            Err(_) => row["url"] = json!("(not an address)"),
        }
        row["headers"] = json!(rows(parts.headers, &mut shown));
        row["signIn"] = json!(parts.sign_in);
        if let Some(secret) = parts.client_secret {
            row["clientSecret"] = key_row(name, "clientSecret", secret, &mut shown, resolver);
        }
    } else {
        let command = parts.command.unwrap_or("");
        row["kind"] = json!("program");
        row["command"] = json!(shown.word("command", command));
        row["args"] = json!(
            parts
                .args
                .iter()
                .take(MAX_ITEMS)
                .enumerate()
                .map(|(at, arg)| shown.word(&format!("args[{at}]"), arg))
                .collect::<Vec<_>>()
        );
        row["folder"] = json!(shown.text("folder", &folder.to_string_lossy()));
        let program = resolve(command, folder, &Search::of_process());
        row["found"] = json!(program.found_at.is_some());
        if let Some(found) = program.found_at {
            row["foundAt"] = json!(shown.text("foundAt", &found.to_string_lossy()));
        }
        row["env"] = json!(rows(parts.env, &mut shown));
        // The only other things the program is handed, by name: their values
        // are the system's and are no part of the digest.
        let own: Vec<String> = parts.env.keys().cloned().collect();
        let also = environment::of_process(program.path, &own);
        let also = environment::names(&also);
        row["usualSettings"] = json!(environment::usual(cfg!(windows), &also));
        // An entry with its own PATH gains nothing on it.
        if let Some(added) = program
            .adds
            .filter(|_| also.iter().any(|one| one == "PATH"))
        {
            row["pathAdds"] = json!(shown.text("pathAdds", &added.to_string_lossy()));
        }
        row["alsoPassed"] = json!(also);
    }
    row["warnings"] = json!(warnings);
    row["digest"] = json!(digest(name, parts, folder));
    row
}
