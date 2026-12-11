use super::{
    ConfigCommand, McpCommand, PackageCommand, PreferencesCommand, RunCommand, SessionsCommand,
};
#[cfg(feature = "databases")]
use super::{ConnectionCommand, ContractsCommand, InvestigationCommand};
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
    #[cfg(feature = "databases")]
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
    #[cfg(feature = "databases")]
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
    #[cfg_attr(
        not(feature = "databases"),
        command(
            about = "Manage explicit project preferences: per-worktree guidance you confirmed yourself. Preferences are guidance, never permissions.",
            long_about = "Manage explicit project preferences: per-worktree guidance you confirmed yourself. Preferences are guidance, never permissions."
        )
    )]
    /// Manage explicit project preferences: per-worktree guidance you
    /// confirmed yourself, stored separately from database knowledge.
    /// Preferences are guidance, never permissions.
    Preferences {
        #[command(subcommand)]
        command: PreferencesCommand,
    },
    #[cfg_attr(
        not(feature = "databases"),
        command(
            about = "Ask one natural-language question; the agent answers it, using its tools in the current folder.",
            long_about = "Ask one natural-language question; the agent answers it, using its tools in the current folder."
        )
    )]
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
    #[cfg(feature = "databases")]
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
    #[cfg(feature = "databases")]
    /// Inspect and manage the knowledge saya recalls: list, show, queue,
    /// remember, forget, or decide a claim.
    Contracts {
        #[command(subcommand)]
        command: ContractsCommand,
    },
    #[cfg(feature = "databases")]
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
    /// Start a job from a goal: `saya run "<goal>" --allow <scopes>` is the
    /// job `saya start` starts, with the scopes as its approval, listed by
    /// `saya job list` like any job. `saya run list|show|log` read runs made
    /// before runs became jobs; `resume` and `cancel` refuse, because an old
    /// run is read, never continued.
    Run {
        /// The job's goal.
        prompt: Option<String>,
        #[cfg_attr(
            not(feature = "databases"),
            arg(
                help = "The job's approved scopes, comma-separated, stated up front. `none` states a read-only job and must stand alone; `workspace-write` lets it write in the folder (`--write .`); `fetch:<scheme>+<host>` limits its web fetch to that host (`--fetch`), approved without a prompt. `command:<program>`, `shell:<command prefix>`, `runner:<program>`, `interpreter:<program>` and `endpoint:<role>=<endpoint>` are refused with a usage error.",
                long_help = "The job's approved scopes, comma-separated, stated up front. `none` states a read-only job and must stand alone; `workspace-write` lets it write in the folder (`--write .`); `fetch:<scheme>+<host>` limits its web fetch to that host (`--fetch`), approved without a prompt. `command:<program>`, `shell:<command prefix>`, `runner:<program>`, `interpreter:<program>` and `endpoint:<role>=<endpoint>` are refused with a usage error."
            )
        )]
        /// The job's approved scopes, comma-separated, stated up front.
        /// `none` states a read-only job and must stand alone;
        /// `workspace-write` lets it write in the folder (`--write .`);
        /// `fetch:<scheme>+<host>` limits its web fetch to that host
        /// (`--fetch`), approved without a prompt; `sql:<connection>` names a
        /// database profile it may query (`--database-profile`).
        /// `command:<program>`, `shell:<command prefix>`, `runner:<program>`,
        /// `interpreter:<program>` and `endpoint:<role>=<endpoint>` are
        /// refused with a usage error.
        #[arg(long, value_name = "SCOPES", value_delimiter = ',')]
        allow: Vec<String>,
        /// Job limits as KEY=VALUE: `wall-clock=<seconds>`
        /// (`--coding-max-elapsed-seconds`), `turns=<n>`
        /// (`--coding-max-logical-model-requests`) or `tokens.orchestrator=<n>`
        /// (`--coding-max-job-tokens`). Any other key is refused with the
        /// `[limits.job]` key to set; a zero is refused as a typo.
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
    #[cfg_attr(
        not(feature = "databases"),
        command(
            about = "Set up saya interactively: choose an AI provider, review the exact file changes, probe the provider (only with your consent), then write. Needs a terminal; for scripts use `saya config init`. Name a cloud route (`azure`, `bedrock` or `vertex`) to go straight to its questions.",
            long_about = "Set up saya interactively: choose an AI provider, review the exact file changes, probe the provider (only with your consent), then write. Needs a terminal; for scripts use `saya config init`. Name a cloud route (`azure`, `bedrock` or `vertex`) to go straight to its questions."
        )
    )]
    /// Set up saya interactively: choose an AI provider and a database
    /// profile, review the exact file changes, probe the database (and, only
    /// with your consent, the provider), then write. Needs a terminal — for
    /// scripts use `saya config init` or `saya demo`. Name a cloud route
    /// (`azure`, `bedrock` or `vertex`) to go straight to its questions.
    Setup {
        /// The cloud route to configure: its questions replace the provider
        /// menu.
        #[arg(value_enum)]
        route: Option<crate::setup::cloud_route::CloudChoice>,
    },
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
    /// Serve the Agent Client Protocol over stdio, so an editor can use Saya
    /// as its agent: the editor speaks newline-delimited JSON-RPC on this
    /// process's stdin/stdout (protocol frames only; logs go to stderr) and the
    /// process exits when stdin closes. Approvals are asked in the editor;
    /// `bypass` is never offered.
    Acp,
    /// Replace this binary with the latest release after verifying its
    /// published SHA-256 checksum. A Homebrew or cargo install is not
    /// replaced: the package manager's command is printed instead.
    Update {
        /// Only report whether a newer release exists; change nothing.
        #[arg(long)]
        check: bool,
    },
    /// Install and manage packages of slash commands and skills from Git
    /// repositories. A package holds text for the model only.
    Package {
        #[command(subcommand)]
        command: PackageCommand,
    },
    /// Manage Saya's locally installed, managed runtimes.
    Runtime {
        #[command(subcommand)]
        command: super::RuntimeCommand,
    },
}
