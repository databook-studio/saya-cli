//! Resolving the `[mcp_servers]` table: every bound applied, every refusal
//! naming the fix.

use std::time::Duration;

use super::remote::{self, McpAuthFile, RemoteMcpServer};
use super::{
    DEFAULT_MCP_CALL_TIMEOUT_MS, DEFAULT_MCP_FIRST_WAIT, DEFAULT_MCP_SEARCH_THRESHOLD,
    DEFAULT_MCP_STARTUP_TIMEOUT_MS, MAX_MCP_ARG_BYTES, MAX_MCP_ARGS, MAX_MCP_CALL_TIMEOUT_MS,
    MAX_MCP_COMMAND_BYTES, MAX_MCP_ENV_NAME_CHARS, MAX_MCP_ENV_VARS, MAX_MCP_SEARCH_THRESHOLD,
    MAX_MCP_SERVER_NAME_CHARS, MAX_MCP_SERVERS, MAX_MCP_STARTUP_TIMEOUT_MS, McpServerFile,
    McpServersFile, McpTransport, ResolvedMcpServer, ResolvedMcpServers, StdioMcpServer,
    is_valid_server_name,
};
use crate::ConfigError;

pub(crate) fn resolve(
    file: &McpServersFile,
    search_threshold: Option<usize>,
) -> Result<ResolvedMcpServers, ConfigError> {
    let search_threshold = search_threshold.unwrap_or(DEFAULT_MCP_SEARCH_THRESHOLD);
    if search_threshold > MAX_MCP_SEARCH_THRESHOLD {
        return Err(invalid(format!(
            "tools.mcp_search_threshold = {search_threshold} is outside \
             0..={MAX_MCP_SEARCH_THRESHOLD}"
        )));
    }
    if file.servers.len() > MAX_MCP_SERVERS {
        return Err(invalid(format!(
            "the table names {} servers; the limit is {MAX_MCP_SERVERS}",
            file.servers.len()
        )));
    }
    let mut servers = Vec::with_capacity(file.servers.len());
    for (name, entry) in &file.servers {
        servers.push(resolve_one(name, entry)?);
    }
    Ok(ResolvedMcpServers {
        servers,
        search_threshold,
        first_wait: DEFAULT_MCP_FIRST_WAIT,
    })
}

/// One entry, with every bound applied and every refusal naming the fix.
fn resolve_one(name: &str, entry: &McpServerFile) -> Result<ResolvedMcpServer, ConfigError> {
    if !is_valid_server_name(name) {
        return Err(invalid(format!(
            "{name:?} is not a server name: use up to {MAX_MCP_SERVER_NAME_CHARS} lowercase \
             letters, digits, `_` or `-`, and no `__` (the double underscore separates the \
             server from the tool in every tool name)"
        )));
    }
    let transport = match (&entry.url, entry.command.as_deref()) {
        (Some(_), Some(_)) => {
            return Err(invalid(format!(
                "mcp_servers.{name} states both `url` and `command`: a remote server has a \
                 `url`, a program has a `command`; keep one"
            )));
        }
        (Some(url), None) => McpTransport::Remote(resolve_remote(name, url, entry)?),
        (None, command) => McpTransport::Stdio(resolve_stdio(name, command, entry)?),
    };
    Ok(ResolvedMcpServer {
        name: name.to_owned(),
        transport,
        startup_timeout: Duration::from_millis(checked_timeout(
            name,
            "startup_timeout_ms",
            entry.startup_timeout_ms,
            DEFAULT_MCP_STARTUP_TIMEOUT_MS,
            MAX_MCP_STARTUP_TIMEOUT_MS,
        )?),
        startup_stated: entry.startup_timeout_ms.is_some(),
        call_timeout: Duration::from_millis(checked_timeout(
            name,
            "call_timeout_ms",
            entry.call_timeout_ms,
            DEFAULT_MCP_CALL_TIMEOUT_MS,
            MAX_MCP_CALL_TIMEOUT_MS,
        )?),
    })
}

/// A remote entry: a usable URL, plain header references, and nothing that
/// belongs to a program.
fn resolve_remote(
    name: &str,
    url: &str,
    entry: &McpServerFile,
) -> Result<RemoteMcpServer, ConfigError> {
    if !entry.args.is_empty() || !entry.env.is_empty() {
        let field = if entry.args.is_empty() { "env" } else { "args" };
        return Err(invalid(format!(
            "mcp_servers.{name}.{field} belongs to a program, and this entry has a `url`: \
             use `headers` for a remote server"
        )));
    }
    let parsed = remote::parse_endpoint(url)
        .map_err(|why| invalid(format!("mcp_servers.{name}.url {why}")))?;
    let oauth = matches!(entry.auth, Some(McpAuthFile::Oauth));
    // Sign-in sends the URL on as the OAuth `resource`, to an authorization
    // server that may be another origin: a query (maybe a credential) must not.
    if oauth && parsed.query().is_some() {
        return Err(invalid(format!(
            "mcp_servers.{name}.url carries a query, and sign-in needs a URL without one: \
             put secrets in `headers`"
        )));
    }
    check_oauth_client(name, oauth, entry)?;
    if entry.headers.len() > remote::MAX_MCP_HEADERS {
        return Err(invalid(format!(
            "mcp_servers.{name}.headers holds {} headers; the limit is {}",
            entry.headers.len(),
            remote::MAX_MCP_HEADERS
        )));
    }
    for header in entry.headers.keys() {
        remote::check_header_name(header, oauth)
            .map_err(|why| invalid(format!("mcp_servers.{name}.headers: {why}")))?;
    }
    Ok(RemoteMcpServer {
        url: parsed.to_string(),
        headers: entry.headers.clone(),
        oauth,
        oauth_client_id: entry.oauth_client_id.clone(),
        oauth_client_secret: entry.oauth_client_secret.clone(),
    })
}

/// A static client: only beside `auth = "oauth"`, a usable id, and a secret
/// only with an id. No message repeats the id.
fn check_oauth_client(name: &str, oauth: bool, entry: &McpServerFile) -> Result<(), ConfigError> {
    if entry.oauth_client_id.is_none() && entry.oauth_client_secret.is_none() {
        return Ok(());
    }
    if !oauth {
        return Err(invalid(format!(
            "mcp_servers.{name}.oauth_client_id belongs to a sign-in: add `auth = \"oauth\"`"
        )));
    }
    let Some(id) = &entry.oauth_client_id else {
        return Err(invalid(format!(
            "mcp_servers.{name}.oauth_client_secret needs mcp_servers.{name}.oauth_client_id"
        )));
    };
    let usable = !id.is_empty()
        && id.len() <= remote::MAX_CLIENT_ID_BYTES
        && id.bytes().all(|b| (0x21..=0x7e).contains(&b));
    if !usable {
        return Err(invalid(format!(
            "mcp_servers.{name}.oauth_client_id must be 1 to {} visible characters, no spaces",
            remote::MAX_CLIENT_ID_BYTES
        )));
    }
    Ok(())
}

/// A stdio entry: a program with bounded words and environment.
fn resolve_stdio(
    name: &str,
    command: Option<&str>,
    entry: &McpServerFile,
) -> Result<StdioMcpServer, ConfigError> {
    if !entry.headers.is_empty()
        || entry.auth.is_some()
        || entry.oauth_client_id.is_some()
        || entry.oauth_client_secret.is_some()
    {
        let field = if !entry.headers.is_empty() {
            "headers"
        } else if entry.auth.is_some() {
            "auth"
        } else {
            "oauth_client_id"
        };
        return Err(invalid(format!(
            "mcp_servers.{name}.{field} is for a remote server, and this entry runs a \
             `command`: state a `url` instead"
        )));
    }
    let command = command.unwrap_or_default();
    if command.is_empty() {
        return Err(invalid(format!(
            "mcp_servers.{name}.command is required: it names the program to run (or state a \
             `url` for a remote server)"
        )));
    }
    if command.len() > MAX_MCP_COMMAND_BYTES {
        return Err(invalid(format!(
            "mcp_servers.{name}.command is longer than {MAX_MCP_COMMAND_BYTES} bytes"
        )));
    }
    if entry.args.len() > MAX_MCP_ARGS {
        return Err(invalid(format!(
            "mcp_servers.{name}.args holds {} words; the limit is {MAX_MCP_ARGS}",
            entry.args.len()
        )));
    }
    if let Some(long) = entry.args.iter().find(|arg| arg.len() > MAX_MCP_ARG_BYTES) {
        return Err(invalid(format!(
            "mcp_servers.{name}.args holds a word of {} bytes; the limit is {MAX_MCP_ARG_BYTES}",
            long.len()
        )));
    }
    if entry.env.len() > MAX_MCP_ENV_VARS {
        return Err(invalid(format!(
            "mcp_servers.{name}.env holds {} variables; the limit is {MAX_MCP_ENV_VARS}",
            entry.env.len()
        )));
    }
    for key in entry.env.keys() {
        check_mcp_env_name(key)
            .map_err(|why| invalid(format!("mcp_servers.{name}.env names {why}")))?;
    }
    Ok(StdioMcpServer {
        command: command.to_owned(),
        args: entry.args.clone(),
        env: entry.env.clone(),
    })
}

/// The name of a variable a server is handed.
pub fn check_mcp_env_name(name: &str) -> Result<(), String> {
    let plain = !name.is_empty()
        && name.chars().count() <= MAX_MCP_ENV_NAME_CHARS
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit());
    if plain {
        return Ok(());
    }
    Err(format!(
        "{name:?}, which is not an environment variable name: use up to \
         {MAX_MCP_ENV_NAME_CHARS} letters, digits and `_`, not starting with a digit"
    ))
}

/// One timeout setting: absent means the default, and a stated value over the
/// ceiling is refused rather than clamped — a clamp would run under a bound
/// the user did not write and did not see.
fn checked_timeout(
    name: &str,
    field: &str,
    stated: Option<u64>,
    default: u64,
    max: u64,
) -> Result<u64, ConfigError> {
    let Some(value) = stated else {
        return Ok(default);
    };
    if value == 0 || value > max {
        return Err(invalid(format!(
            "mcp_servers.{name}.{field} = {value} is outside 1..={max}"
        )));
    }
    Ok(value)
}

fn invalid(reason: String) -> ConfigError {
    ConfigError::InvalidMcpServers { reason }
}
