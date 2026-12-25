use super::DoctorTaskArg;
use clap::Subcommand;

#[derive(Debug, Clone, Subcommand)]
pub enum McpCommand {
    #[cfg(feature = "databases")]
    /// Start the stdio MCP server and serve until stdin closes: `initialize`
    /// and `ping` are answered, `tools/list` names the allowed tools, and
    /// `tools/call` runs them under the same read-only gates the CLI uses.
    /// Exits 0 on stdin EOF. Nothing but protocol frames is ever written to
    /// stdout, so a client's transcript stays clean.
    Serve {
        /// Connection profile allowed to this server; repeatable to serve
        /// several. The allowlist is fixed at startup — without any value,
        /// the configured default profile forms it, and with none configured
        /// the server starts empty.
        #[arg(long = "profile", value_name = "P")]
        profile: Vec<String>,
    },
    /// Sign in to a remote MCP server that states `auth = "oauth"`: opens
    /// your browser to the server's own sign-in page, waits for it to finish
    /// on a local port, and keeps the tokens in the OS key store — never in a
    /// file. Sessions and jobs then refresh them on their own.
    Login {
        /// The server's name in `[mcp_servers.<name>]`.
        #[arg(value_name = "SERVER")]
        server: String,
    },
    /// List the configured MCP servers and, for each remote server that signs
    /// in, whether it is signed in, signed out, or expired (and whether a
    /// refresh token is kept). Reads the OS key store; prints no URL and no
    /// token.
    List,
    /// Add an MCP server to your own configuration, or change one with
    /// `--replace`. Shows the whole command or address and the keys it would be
    /// handed, then asks. Keys are named, never typed.
    Add(crate::mcp::terminal::Add),
    /// Remove an MCP server from your own configuration. Stored keys are named,
    /// not deleted.
    Remove {
        /// The server's name in `[mcp_servers.<name>]`.
        #[arg(value_name = "SERVER")]
        server: String,
    },
    /// Start or contact one configured server, list its tools and stop it.
    /// Says what it starts first.
    Test {
        /// The server's name in `[mcp_servers.<name>]`.
        #[arg(value_name = "SERVER")]
        server: String,
    },
    /// Forget the stored sign-in for a remote MCP server.
    Logout {
        /// The server's name in `[mcp_servers.<name>]`.
        #[arg(value_name = "SERVER")]
        server: String,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum SessionsCommand {
    /// List saved sessions with their sizes.
    List,
    /// Delete one saved session by id (never prompts; refuses a live session).
    Delete {
        /// The id of the saved session to delete.
        #[arg(value_name = "SESSION_ID")]
        id: String,
        /// Delete it even though a writing worker's changes were not applied;
        /// those changes go with it.
        #[arg(long)]
        force: bool,
    },
    #[cfg_attr(
        not(feature = "databases"),
        command(
            about = "Write one saved session as a redacted Markdown transcript: its turns, one-line tool steps and direct-command count. Refuses to replace an existing file unless `--overwrite` is given.",
            long_about = "Write one saved session as a redacted Markdown transcript: its turns, one-line tool steps and direct-command count. Refuses to replace an existing file unless `--overwrite` is given."
        )
    )]
    /// Write one saved session as a redacted Markdown transcript: its turns,
    /// one-line tool steps and direct-command count, never a database row or
    /// a connection string. Refuses to replace an existing file unless
    /// `--overwrite` is given.
    Export {
        /// The id of the saved session to export.
        #[arg(value_name = "SESSION_ID")]
        id: String,
        /// Where to write the Markdown file (default:
        /// `./saya-session-<id>.md`).
        #[arg(long, value_name = "PATH")]
        output: Option<std::path::PathBuf>,
        /// Replace the file if it already exists.
        #[arg(long)]
        overwrite: bool,
    },
}

/// The choices you asked Saya to remember, kept in `MEMORY.md` in its data
/// folder: yours to edit, never permissions.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum PreferencesCommand {
    /// List the choices that apply here and the file they are in; never
    /// permissions.
    List {
        /// Only the ones that apply everywhere.
        #[arg(long)]
        everywhere: bool,
    },
    /// Add one choice for this project; never permissions.
    Add {
        /// The choice as one line of plain text, no secrets.
        #[arg(value_name = "TEXT")]
        text: String,
        /// Apply it in every project.
        #[arg(long)]
        everywhere: bool,
    },
    /// Replace one choice's text; never permissions.
    Edit {
        /// The preference id to edit, from `saya preferences list`.
        #[arg(value_name = "ID")]
        id: String,
        /// The replacement text.
        #[arg(value_name = "TEXT")]
        text: String,
    },
    /// Forget one choice; never permissions.
    Forget {
        /// The preference id to forget, from `saya preferences list`.
        #[arg(value_name = "ID")]
        id: String,
    },
    /// Forget every choice kept for this project; never permissions.
    ForgetAll,
}

#[derive(Debug, Clone, Subcommand)]
pub enum KeyCommand {
    /// Read an API key from stdin (hidden on a terminal) and store it under
    /// NAME in the OS key store, replacing any existing entry.
    Set {
        /// The entry name that `{ keyring = "NAME" }` refers to.
        #[arg(value_name = "NAME")]
        name: String,
    },
    /// Remove the entry stored under NAME from the OS key store.
    Delete {
        /// The entry name to remove.
        #[arg(value_name = "NAME")]
        name: String,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum ConfigCommand {
    /// Write starter config.toml and connections.toml templates to your user
    /// config directory (the trusted layer), so a following command does not
    /// warn. Pass `--project` to write this project's untrusted `.saya/` pair
    /// instead — for team-shared, non-secret settings checked into a repo.
    Init {
        /// Write to this project's `.saya/` instead of your user config
        /// directory. The project layer is untrusted, so a command run
        /// afterward warns until you pass `--trust-project-config`.
        #[arg(long)]
        project: bool,
    },
    #[cfg_attr(
        not(feature = "databases"),
        command(
            about = "Diagnose configuration: what provider endpoint is configured? Exits non-zero (3) when the setup cannot run, so a script can tell.",
            long_about = "Diagnose configuration: what provider endpoint is configured? Exits non-zero (3) when the setup cannot run, so a script can tell."
        )
    )]
    /// Diagnose configuration: secrets resolve? what provider endpoint is
    /// configured? Exits non-zero (3) when the setup cannot run a query, so a
    /// script can tell.
    Doctor {
        #[cfg_attr(
            not(feature = "databases"),
            arg(
                help = "Report one task's readiness from the resolved configuration: ai (a provider and its key reference), coding (an AI provider plus a project directory). No network calls.",
                long_help = "Report one task's readiness from the resolved configuration: ai (a provider and its key reference), coding (an AI provider plus a project directory). No network calls."
            )
        )]
        /// Report one task's readiness from the resolved configuration:
        /// query (a database profile), ai (a provider and its key reference),
        /// coding (an AI provider plus a project directory). No network calls.
        #[arg(long, value_enum)]
        task: Option<DoctorTaskArg>,
        /// With `--task ai` or `--task coding`, also look for local model
        /// runtimes (Ollama, LM Studio, llama.cpp, vLLM) on this machine's
        /// loopback default ports and list their models. The only network
        /// access the doctor ever makes, and only when asked for here.
        #[arg(long, requires = "task")]
        discover_local: bool,
    },
    /// Store or remove an API key in the OS key store, for use as
    /// `api_key = { keyring = "<name>" }`. The key is read from stdin without
    /// echo and is never printed.
    Key {
        #[command(subcommand)]
        command: KeyCommand,
    },
    /// Print the effective (redacted) configuration as JSON.
    Show {
        /// Also show which layer (default, user file, project file,
        /// environment, command line) supplied each setting. Values are
        /// redacted exactly as without this flag.
        #[arg(long)]
        explain: bool,
    },
}
