//! The two agent-shaped job commands a script also runs: `saya start` and
//! `saya follow-up`. Each states its request plus the repository and the
//! trusted program directory every coding launch carries.

use super::{CodingCommand, ThemeArg};
use clap::Args;
use std::path::PathBuf;

/// Start a job using the configured provider and owned
/// checkouts.
///
/// One positional is the task and the job gets a fresh id; two are an exact
/// durable `<id> <task>`.
#[derive(Debug, Clone, PartialEq, Eq, Args)]
#[command(override_usage = "saya start [OPTIONS] [ID] <TASK>")]
pub struct StartCommand {
    /// Original repository to snapshot; never a child-provided path.
    #[arg(long, default_value = ".")]
    pub repository: PathBuf,
    /// Trusted directory containing installed programs for confined commands.
    #[arg(long, default_value_os_t = super::default_program_dir())]
    pub program_dir: PathBuf,
    /// `<TASK>`, or `<ID> <TASK>` to name the job: an exact durable id (use a
    /// new id for a new task), then the task to give the agent.
    #[arg(value_names = ["ID", "TASK"], num_args = 1..=2, required = true)]
    pub words: Vec<String>,
    /// Repository-relative paths this job may edit (repeatable; `.` covers all).
    #[arg(long = "write")]
    pub write_paths: Vec<String>,
    #[cfg(feature = "databases")]
    /// Existing database profiles for read-only queries (repeatable).
    #[arg(long = "database-profile")]
    pub database_profiles: Vec<String>,
    #[cfg(not(feature = "databases"))]
    #[arg(skip)]
    pub database_profiles: Vec<String>,
    /// Web destinations `web_fetch` is limited to, as `<scheme>+<host>`
    /// (repeatable); stating one approves that host and no other.
    #[arg(long = "fetch", value_name = "SCHEME+HOST")]
    pub fetch: Vec<String>,
    /// Start plan-first: read tools only until an operator approves a plan.
    #[arg(long)]
    pub plan: bool,
    /// Explicitly preauthorize this exact task and the stated write scope.
    #[arg(long)]
    pub approve: bool,
    /// Edit this folder in place even when `[job] root_mode = "managed"`.
    #[arg(long = "in-place")]
    pub in_place: bool,
    /// Create a managed checkout instead of editing this folder in place.
    #[arg(long, visible_aliases = ["checkout", "worktree"], conflicts_with = "in_place")]
    pub managed: bool,
    /// Accepted for compatibility; the TUI owns the palette.
    #[arg(long, value_enum, hide = true, global = true)]
    pub theme: Option<ThemeArg>,
    /// Accepted for compatibility; the TUI owns the transcript.
    #[arg(long, hide = true, global = true)]
    pub show_thinking: bool,
}

impl StartCommand {
    /// The request a coding launch is composed from.
    ///
    /// The tool list is empty on purpose: `--tools` is the global flag, and
    /// the launch resolves it into the runtime before the job starts, so
    /// nothing is stated per subcommand. The session-only spelling, which has
    /// no launch to resolve into, fills the same field through its own parser.
    pub fn into_coding(mut self) -> CodingCommand {
        let task = self.words.pop().unwrap_or_default();
        let id = self
            .words
            .pop()
            .unwrap_or_else(|| crate::commands::coding::generate_job_id().to_string());
        CodingCommand::Start {
            id,
            task,
            write_paths: self.write_paths,
            database_profiles: self.database_profiles,
            fetch: self.fetch,
            tools: Vec::new(),
            plan: self.plan,
            approve: self.approve,
            in_place: self.in_place,
            managed: self.managed,
        }
    }

    /// The request and the two paths a coding launch is composed from. The
    /// root mode rides on the command itself.
    pub fn into_parts(self) -> (CodingCommand, PathBuf, PathBuf) {
        let repository = self.repository.clone();
        let program_dir = self.program_dir.clone();
        (self.into_coding(), repository, program_dir)
    }
}

/// Run a bounded new invocation of a completed child in its original owned
/// checkout.
#[derive(Debug, Clone, PartialEq, Eq, Args)]
pub struct FollowUpCommand {
    /// Original repository to snapshot; never a child-provided path.
    #[arg(long, default_value = ".")]
    pub repository: PathBuf,
    /// Trusted directory containing installed programs for confined commands.
    #[arg(long, default_value_os_t = super::default_program_dir())]
    pub program_dir: PathBuf,
    /// Durable job id.
    pub id: String,
    /// Existing child agent id.
    pub agent: String,
    /// Exact predecessor completion sequence, printed by events/notes/status.
    #[arg(long)]
    pub expected_completion_sequence: u64,
    /// Untrusted repair context; at most 4096 bytes, never a capability grant.
    pub instruction: String,
    /// Renew the job's exact current scope for this explicit follow-up.
    #[arg(long)]
    pub approve: bool,
    /// Accepted and ignored: a follow-up follows the job's recorded root mode.
    #[arg(long = "in-place")]
    pub in_place: bool,
    /// Accepted and ignored: a follow-up follows the job's recorded mode.
    #[arg(long, alias = "worktree", conflicts_with = "in_place")]
    pub managed: bool,
}

impl FollowUpCommand {
    /// The request a follow-up is composed from.
    pub fn into_coding(self) -> CodingCommand {
        CodingCommand::FollowUp {
            id: self.id,
            agent: self.agent,
            expected_completion_sequence: self.expected_completion_sequence,
            instruction: self.instruction,
            approve: self.approve,
            in_place: self.in_place,
            managed: self.managed,
        }
    }

    /// The request and the two paths a coding launch is composed from. The
    /// root mode rides on the command itself.
    pub fn into_parts(self) -> (CodingCommand, PathBuf, PathBuf) {
        let repository = self.repository.clone();
        let program_dir = self.program_dir.clone();
        (self.into_coding(), repository, program_dir)
    }
}

#[cfg(test)]
#[path = "agent_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "worktree_flag_tests.rs"]
mod worktree_flag_tests;
