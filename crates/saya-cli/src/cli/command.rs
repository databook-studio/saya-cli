use super::{
    ConfigCommand, ConnectionCommand, ContractsCommand, InvestigationCommand, McpCommand,
    PreferencesCommand, RunCommand, SessionsCommand,
};
use clap::Subcommand;

#[derive(Debug, Clone, Subcommand)]
pub enum Command {
    /// The retired `saya coding` spelling: it still parses, so the answer
    /// names where each verb moved. Hidden from `--help`.
    #[command(hide = true)]
    Coding {
        #[command(subcommand)]
        command: Option<super::RetiredCoding>,
    },
    /// Operate one durable job's lifecycle: export, review, apply,
    /// resume, reconcile, rewind, or repair it and its owned checkouts. The
    /// agent-shaped controls are `saya start`, `saya follow-up`, and the
    /// interactive session's own commands.
    Job {
        /// Original repository to snapshot; never a child-provided path.
        #[arg(long, default_value = ".")]
        repository: std::path::PathBuf,
        /// Trusted directory containing installed programs for confined commands.
        #[arg(long, default_value_os_t = super::default_program_dir())]
        program_dir: std::path::PathBuf,
        /// Accepted for compatibility; the TUI owns the palette.
        #[arg(long, value_enum, hide = true, global = true)]
        theme: Option<super::ThemeArg>,
        /// Accepted for compatibility; the TUI owns the transcript.
        #[arg(long, hide = true, global = true)]
        show_thinking: bool,
        #[command(subcommand)]
        command: super::CodingCommand,
    },
    /// Start a job using the configured provider and owned
    /// checkouts, attached.
    Start(super::StartCommand),
    /// Run a bounded new invocation of a completed child in its original owned
    /// checkout.
    FollowUp(super::FollowUpCommand),
    /// Build (or reuse) the deterministic demo database — synthetic customers
    /// and orders designed to exercise tricky SQL — and open it read-only in
    /// an interactive session. Without a terminal (or with `--non-interactive`)
    /// it prints the database and connections paths, the launch command, and
    /// example SQL instead of launching.
    Demo {
        /// Rebuild the demo database even when a current fixture already
        /// exists on disk.
        #[arg(long)]
        reset: bool,
    },
    /// Manage saya's configuration: write starter templates, diagnose setup,
    /// or print the effective configuration.
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Inspect configured database connections: list profiles, test one, or
    /// read a profile's schema.
    Connection {
        #[command(subcommand)]
        command: ConnectionCommand,
    },
    /// Manage saved interactive sessions: list the stored sessions with
    /// their sizes, or delete one explicitly. Never automatic, never
    /// prompted.
    Sessions {
        #[command(subcommand)]
        command: SessionsCommand,
    },
    /// Manage explicit project preferences: per-worktree guidance you
    /// confirmed yourself, stored separately from database knowledge.
    /// Preferences are guidance, never permissions.
    Preferences {
        #[command(subcommand)]
        command: PreferencesCommand,
    },
    /// Ask one natural-language question about the database; the agent writes
    /// and runs the bounded read-only SQL itself. For raw SQL, use `saya query`.
    Ask {
        /// The question to ask. Omit it to read the question from `--file`, or
        /// from stdin when input is piped in.
        prompt: Option<String>,
        /// Read the question from this file instead of the positional
        /// `[PROMPT]`.
        #[arg(long)]
        file: Option<std::path::PathBuf>,
    },
    /// Run bounded read-only SQL directly against the database, bypassing the
    /// agent. For a natural-language question, use `saya ask`.
    Query {
        /// The SQL to run. Omit it to read the statement from `--file`, or from
        /// stdin when input is piped in.
        #[arg(long)]
        sql: Option<String>,
        /// Read the SQL from this file instead of `--sql`.
        #[arg(long)]
        file: Option<std::path::PathBuf>,
    },
    /// Inspect and manage the knowledge saya recalls: list, show, queue,
    /// remember, forget, or decide a claim.
    Contracts {
        #[command(subcommand)]
        command: ContractsCommand,
    },
    /// Manage saved investigations: save a bounded read-only SQL query as a
    /// portable JSON document (no credentials, rows, or machine state), list
    /// or show the saved definitions, replay one with `run`, export or import
    /// one as a portable JSON file, or delete one. Saving validates the SQL
    /// with the same read-only gate execution uses but never runs it, and no
    /// connection is made. Review the saved SQL before sharing: literals are
    /// stored verbatim.
    Investigation {
        #[command(subcommand)]
        command: InvestigationCommand,
    },
    /// Run a long-running, resumable job against the configured database:
    /// `saya run "<goal>"` plans and executes it step by step, pausing (never
    /// silently stopping) when a budget trips; `saya run
    /// resume|cancel|list|show|log` manage runs. Scopes must be declared up front with `--allow`:
    /// a headless run pre-authorizes them, an interactive terminal approves
    /// the bound plan, its scopes, and its budgets once.
    Run {
        /// The run's goal.
        prompt: Option<String>,
        /// Approved capability scopes, comma-separated. `none` states a
        /// deliberately read-only run — the empty scope set — and must stand
        /// alone. The wired scopes bind: `workspace-write` (writes outside
        /// reads), `fetch:<scheme>+<host>`
        /// (network fetches to that scheme and bare host), and
        /// `sql:<connection>` seeds the run's decider with the connection's
        /// per-call grant: under `--approval-mode ask`, the read-shaped SQL
        /// tools' calls that name that connection run without asking, and a
        /// resume re-derives the grant from the run's journal.
        /// `command:<program>` is refused with a usage error: a run is
        /// unattended and this scope names unconfined host execution — a
        /// run's steps run commands with the `shell` tool instead.
        /// `shell:<command prefix>` is refused with a usage error: it names a
        /// session's grant for the `shell` tool, and a run composes no session
        /// grant store.
        /// `runner:<program>` and `interpreter:<program>` are refused with a
        /// usage error: those doors do not exist, and the `shell` tool runs
        /// a run's commands. `endpoint:<role>=<endpoint>` is refused with a
        /// usage error: per-step endpoint roles are not bound. A run states
        /// its scopes up front or does not start —
        /// nothing runs unapproved.
        #[arg(long, value_name = "SCOPES", value_delimiter = ',')]
        allow: Vec<String>,
        /// Budget overrides as KEY=VALUE: `wall-clock=<seconds>`,
        /// `turns=<n>`, `tool-calls=<n>`, or `tokens.orchestrator=<n>` —
        /// the only token ceiling a run accepts, since every episode calls
        /// the orchestrator endpoint. Unset keys fall back to `[limits.run]`; a
        /// zero ceiling is refused as a typo, not clamped.
        #[arg(long, value_name = "KEY=VALUE")]
        budget: Vec<String>,
        #[command(subcommand)]
        command: Option<RunCommand>,
    },
    /// Generate shell completion scripts for `saya`.
    Completions {
        /// Shell to generate completions for.
        #[arg(long, value_enum)]
        shell: clap_complete::Shell,
    },
    /// Set up saya interactively: choose an AI provider and a database
    /// profile, review the exact file changes, probe the database (and, only
    /// with your consent, the provider), then write. Needs a terminal — for
    /// scripts use `saya config init` or `saya demo`.
    Setup,
    /// Serve the Model Context Protocol over stdio: a client
    /// (the MCP Inspector or any MCP host) speaks newline-delimited
    /// JSON-RPC on this process's stdin/stdout — protocol frames only, logs on
    /// stderr, exit on stdin EOF. The toolset is bounded to the startup
    /// allowlist: the `--profile` values, else the configured default profile;
    /// `list_profiles` reports names and dialects only, and no client can
    /// widen the set. Row-returning tools additionally need data sharing to
    /// be allowed (`--allow-data-sharing` or config).
    Mcp {
        #[command(subcommand)]
        command: McpCommand,
    },
    /// Replace this binary with the latest release after verifying its
    /// published SHA-256 checksum. A Homebrew or cargo install is not
    /// replaced: the package manager's command is printed instead.
    Update {
        /// Only report whether a newer release exists; change nothing.
        #[arg(long)]
        check: bool,
    },
    /// Manage Saya's locally installed, managed runtimes.
    Runtime {
        #[command(subcommand)]
        command: super::RuntimeCommand,
    },
}
