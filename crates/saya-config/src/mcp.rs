//! The `[mcp_servers.<name>]` table: the Model Context Protocol servers a
//! surface may start and ask for tools.
//!
//! Saya is already an MCP *server* (`saya mcp serve`). This table is the other
//! direction: each entry names a server the agent may use, and every tool that
//! server advertises becomes callable as `mcp__<name>__<tool>`.
//!
//! ```toml
//! [mcp_servers.files]            # a program, spoken to over stdio
//! command = "mcp-server-files"
//! args = ["--root", "."]
//! env = { FILES_TOKEN = { env = "SAYA_FILES_TOKEN" } }
//!
//! [mcp_servers.team]             # a remote server, spoken to over HTTP
//! url = "https://mcp.example.com/mcp"
//! auth = "oauth"                 # `saya mcp login team` signs in
//! headers = { X-Team = { env = "SAYA_TEAM" } }
//! ```
//!
//! Four rules the table states once, here:
//!
//! - **Nothing is started by default.** With no table, no server exists and no
//!   surface advertises an `mcp__` tool at all.
//! - **`command` or `url`, never both.** An entry that named both would leave
//!   the user unsure which one runs, and one that named neither would resolve
//!   to "no server" while looking configured; both are refused ([`remote`]
//!   holds the remote rules, including HTTPS-only off the loopback interface).
//! - **`env` and `headers` hold references, never values.** Each value is a
//!   [`SecretRef`] like every other secret in this tree, and a literal is
//!   refused by [`crate::ConfigFile::from_toml`]'s inline-secret check before
//!   this module sees it.
//! - **A table that stays small.** Every bound is applied at resolve time.
//!
//! The table is protected whole (see [`crate::layers`]): a repository's
//! `.saya/config.toml` is untrusted input, and every entry here names a
//! program that runs on the user's host or a host that receives the model's
//! arguments. A model-writable file must not be able to add a server, replace
//! one, or retarget one — `url`, `headers` and `auth` ride on that rule with
//! no rule of their own.
//!
//! Every bound is applied at resolve time, so the client never has to
//! re-check a command it is about to run.

mod merge;
mod remote;
mod resolve;

pub(crate) use merge::merge;
pub use remote::{
    MAX_MCP_HEADERS, MAX_MCP_URL_BYTES, McpAuthFile, RemoteMcpServer, check_mcp_header_name,
    check_mcp_url,
};
pub use resolve::check_mcp_env_name;
pub(crate) use resolve::resolve;

use std::collections::BTreeMap;
use std::time::Duration;

use saya_types::SecretRef;
use serde::Deserialize;

/// How many servers one configuration may name. Each entry is a process, and
/// they start at session or job start, so the count bounds that startup — not
/// a policy a user widens by writing more entries.
pub const MAX_MCP_SERVERS: usize = 8;

/// A server name's character ceiling. The name is half of every tool name it
/// contributes (`mcp__<name>__<tool>`), and the whole of what an operator
/// writes in `[tools] allow`.
pub const MAX_MCP_SERVER_NAME_CHARS: usize = 32;

/// The command's byte ceiling: it is one program path, and the same bound a
/// `shell` call's command carries.
pub const MAX_MCP_COMMAND_BYTES: usize = 4096;

/// The argv bounds: how many words, and how many bytes each.
pub const MAX_MCP_ARGS: usize = 64;
pub const MAX_MCP_ARG_BYTES: usize = 4096;

/// The environment bounds: how many variables one server may be handed, and
/// how long a variable's name may be.
pub const MAX_MCP_ENV_VARS: usize = 32;
pub const MAX_MCP_ENV_NAME_CHARS: usize = 64;

/// How long a server is given to answer `initialize` when its entry names no
/// timeout, and the ceiling an entry may not exceed. Generous, because a
/// server's first start may download what it runs. A server that misses its
/// bound is killed and its tools are absent — the failure is reported.
pub const DEFAULT_MCP_STARTUP_TIMEOUT_MS: u64 = 30_000;
pub const MAX_MCP_STARTUP_TIMEOUT_MS: u64 = 30_000;

/// How long a run's first message waits for a server whose entry names no
/// timeout. One that is ready later joins at the next turn; an entry's own
/// timeout is waited for in full.
pub const DEFAULT_MCP_FIRST_WAIT: Duration = Duration::from_secs(5);

/// The same two bounds for one `tools/call`. The default is generous because a
/// server's tool may legitimately do slow work; the ceiling keeps a hung
/// server from holding a turn forever.
pub const DEFAULT_MCP_CALL_TIMEOUT_MS: u64 = 60_000;
pub const MAX_MCP_CALL_TIMEOUT_MS: u64 = 600_000;

/// How many MCP tools a surface advertises in full before it offers
/// `mcp_search` instead (`[tools] mcp_search_threshold`). A setup at or below
/// it advertises every tool exactly as it always did.
pub const DEFAULT_MCP_SEARCH_THRESHOLD: usize = 10;

/// The ceiling for that setting: the most tools eight servers can offer, so a
/// larger number could only mean "never search", which this already says.
pub const MAX_MCP_SEARCH_THRESHOLD: usize = 512;

/// Whether `name` may be a server name. Lowercase letters, digits, `_` and
/// `-`, and never `__`: the double underscore is the namespace separator, so a
/// name carrying one would make `mcp__a__b__c` ambiguous between the server
/// `a` and the server `a__b`.
pub fn is_valid_server_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_MCP_SERVER_NAME_CHARS
        && !name.contains("__")
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Raw trusted `[mcp_servers]` settings: one entry per server, keyed by the
/// name its tools are namespaced under. The table stays a plain map until the
/// layers merge.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(transparent)]
pub struct McpServersFile {
    pub servers: BTreeMap<String, McpServerFile>,
}

/// One `[mcp_servers.<name>]` entry.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct McpServerFile {
    /// The program to run as a stdio MCP server. Required: an entry without
    /// one names nothing to start.
    #[serde(default)]
    pub command: Option<String>,
    /// The program's arguments, verbatim — no shell parses them.
    #[serde(default)]
    pub args: Vec<String>,
    /// Extra environment variables, each a reference. A server inherits
    /// nothing else from this process: the environment is what the entry
    /// states, so a credential in the operator's shell does not reach a
    /// third-party program by accident.
    #[serde(default)]
    pub env: BTreeMap<String, SecretRef>,
    /// A remote server's URL: `https`, or `http` on the loopback interface
    /// only. Mutually exclusive with `command`.
    #[serde(default)]
    pub url: Option<String>,
    /// Extra request headers for a remote server, each a reference — never a
    /// value. Remote servers only.
    #[serde(default)]
    pub headers: BTreeMap<String, SecretRef>,
    /// How a remote server is signed in to. Absent means no sign-in; the
    /// only scheme is `"oauth"`, completed by `saya mcp login <server>`.
    #[serde(default)]
    pub auth: Option<McpAuthFile>,
    /// A pre-registered OAuth client id, used instead of dynamic client
    /// registration for a server that does not offer it. Needs
    /// `auth = "oauth"`. It is an identifier, not a secret.
    #[serde(default)]
    pub oauth_client_id: Option<String>,
    /// The matching client secret, as a reference — never a value. Needs
    /// `oauth_client_id`; absent means a public client.
    #[serde(default)]
    pub oauth_client_secret: Option<SecretRef>,
    /// How long this server is given to answer `initialize`. Absent means
    /// [`DEFAULT_MCP_STARTUP_TIMEOUT_MS`].
    #[serde(default)]
    pub startup_timeout_ms: Option<u64>,
    /// How long one `tools/call` may take. Absent means
    /// [`DEFAULT_MCP_CALL_TIMEOUT_MS`].
    #[serde(default)]
    pub call_timeout_ms: Option<u64>,
}

/// A stdio server, validated: the program, its words, and the environment it
/// is handed.
#[derive(Debug, Clone, PartialEq)]
pub struct StdioMcpServer {
    pub(crate) command: String,
    pub(crate) args: Vec<String>,
    pub(crate) env: BTreeMap<String, SecretRef>,
}

impl StdioMcpServer {
    /// The program to run.
    pub fn command(&self) -> &str {
        &self.command
    }

    /// The program's arguments, verbatim.
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// The extra environment, as references. Values are resolved only when
    /// the server is started.
    pub fn env(&self) -> &BTreeMap<String, SecretRef> {
        &self.env
    }
}

/// How a server is reached.
#[derive(Debug, Clone, PartialEq)]
pub enum McpTransport {
    /// A program, spoken to over its stdin and stdout.
    Stdio(StdioMcpServer),
    /// A remote server, spoken to over HTTP.
    Remote(RemoteMcpServer),
}

/// One server, validated: everything the client needs to reach it, with every
/// bound already applied.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMcpServer {
    pub(crate) name: String,
    pub(crate) transport: McpTransport,
    pub(crate) startup_timeout: Duration,
    pub(crate) startup_stated: bool,
    pub(crate) call_timeout: Duration,
}

impl ResolvedMcpServer {
    /// The name its tools are namespaced under.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How this server is reached.
    pub fn transport(&self) -> &McpTransport {
        &self.transport
    }

    /// How long this server is given to answer `initialize`.
    pub fn startup_timeout(&self) -> Duration {
        self.startup_timeout
    }

    /// The same server, given `timeout` to start unless its entry states a
    /// time of its own.
    #[must_use]
    pub fn starting_within(mut self, timeout: Duration) -> Self {
        if !self.startup_stated {
            self.startup_timeout = timeout;
        }
        self
    }

    /// How long one call to this server's tools may take.
    pub fn call_timeout(&self) -> Duration {
        self.call_timeout
    }
}

/// The resolved `[mcp_servers]` table. Empty — the default — is what "no MCP
/// server is configured" means everywhere downstream.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMcpServers {
    pub servers: Vec<ResolvedMcpServer>,
    /// How many tools are advertised in full before `mcp_search` replaces them.
    pub search_threshold: usize,
    /// How long a run's first message waits for a server that states no time.
    pub first_wait: Duration,
}

impl Default for ResolvedMcpServers {
    fn default() -> Self {
        Self {
            servers: Vec::new(),
            search_threshold: DEFAULT_MCP_SEARCH_THRESHOLD,
            first_wait: DEFAULT_MCP_FIRST_WAIT,
        }
    }
}

impl ResolvedMcpServers {
    /// Whether any server is configured at all. A surface with none composes
    /// no MCP client and advertises no `mcp__` tool.
    pub fn is_empty(&self) -> bool {
        self.servers.is_empty()
    }

    /// How long a run's first message waits for `server`.
    pub fn first_wait_for(&self, server: &ResolvedMcpServer) -> Duration {
        if server.startup_stated {
            server.startup_timeout
        } else {
            self.first_wait
        }
    }
}
