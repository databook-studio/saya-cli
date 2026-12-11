//! What one chat operation may touch, and the two typed requests it can raise.
//!
//! A context holds the session's own handles and nothing of the engine's: the
//! run's shared [`ModeCell`] — the one cell every decider reads, so a mode
//! stated here is in force from the next call — and whether this process's
//! configuration allows `bypass` at all.
//!
//! The operations themselves live next door ([`super::ops`]); this file holds
//! only what they may read and move, so a surface can tell what a command
//! touches without reading a command's body.
//!
//! A context change never happens here. [`RolloverRequest`] states what changed
//! and the session performs the rollover; the wording of a refusal is the mode
//! module's, so `/mode` cannot refuse the same request in two sentences.

use saya_agent::PermissionMode;

use crate::agent::tools::shell_policy::ModeCell;
use crate::chat::ops_status::Section;
#[cfg(feature = "databases")]
use crate::cli::InvestigationCommand;
use crate::cli::PreferencesCommand;
use crate::commands::recovery::RecoveryCommand;
use crate::interactive::session::commands::approval_name;
use crate::interactive::session::lifecycle::notes::NotesCommand;
use crate::interactive::session::permissions::mode;
#[cfg(feature = "databases")]
use crate::slash::ExportRequest;
use crate::slash::{ModeRequest, PermissionsRequest, RewindRequest};

/// The session's handles, as one operation sees them.
pub(crate) struct OpsContext {
    /// The run's mode cell: a switch stated here is what the next call reads.
    mode: ModeCell,
    /// Whether this process's configuration allows `bypass`.
    allow_bypass: bool,
}

impl OpsContext {
    /// A context over the run's cell, with `bypass` allowed or withheld.
    pub(crate) fn new(mode: ModeCell, allow_bypass: bool) -> Self {
        Self { mode, allow_bypass }
    }

    /// What the run's next call reads, in the mode module's own words.
    pub(crate) fn mode_words(&self) -> String {
        format!(
            "mode: the run's next call reads {}",
            approval_name(self.mode.get())
        )
    }

    /// States `next` on the run's cell and answers with the words the operator
    /// reads.
    ///
    /// The rule is the job adapter's ([`mode::stated_posture`]): a mode states
    /// its own consent posture, `plan` states `read-only` — the posture its own
    /// words name — and a switch never widens a cell already narrower than
    /// that. Refused for `bypass` while this process withholds it, and by a
    /// frozen cell, so a refused switch leaves the cell exactly as it found it.
    pub(crate) fn state_mode(&self, next: PermissionMode) -> Result<String, String> {
        if next == PermissionMode::Bypass && !self.allow_bypass {
            return Err(mode::BYPASS_REFUSAL.to_owned());
        }
        let (consent, _agent_mode) = next.decompose();
        let current = self.mode.get();
        let Some(posture) = mode::stated_posture(consent, current) else {
            return Ok(format!(
                "mode: {} — the run keeps its mode: {} is narrower than read-only, and a switch never widens it",
                mode::name(next),
                approval_name(current)
            ));
        };
        self.mode
            .set(posture)
            .map_err(|_| mode::FROZEN_REFUSAL.to_owned())?;
        Ok(format!(
            "mode: {} — the run's next call reads {}",
            mode::name(next),
            approval_name(posture)
        ))
    }
}

/// A context change that needs a rollover: the session performs it, and an
/// operation only ever states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RolloverRequest {
    /// What changed.
    pub(crate) change: ContextChange,
    /// The value the command stated, where it stated one.
    pub(crate) value: Option<String>,
}

/// The change a command makes, which is what makes it a rollover.
///
/// The first six are context the next request is built from; the last four
/// empty or shrink the conversation itself, and each needs a fresh epoch for
/// the same reason — the seed of the epoch that follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContextChange {
    #[cfg(feature = "databases")]
    /// `/connect <profile>` — the primary database.
    Connect,
    #[cfg(feature = "databases")]
    /// `/include <profile>` — a secondary database.
    Include,
    #[cfg(feature = "databases")]
    /// `/exclude <profile>` — remove one.
    Exclude,
    /// `/provider <name>` — the model provider.
    Provider,
    /// `/model <name>` — the model.
    Model,
    /// `/privacy <on|off>` — the data-sharing gate.
    Privacy,
    /// `/clear` — a fresh conversation with no seed.
    Clear,
    /// `/compact` — a summary replaces the turns it covers.
    Compact,
    /// `/resume <id>` — a saved session's record.
    Resume,
    /// `/compact --new-session` — a compaction that continues in a smaller
    /// successor keeping the summary and the tail. `/rotate` is this change's
    /// one-release alias, so the two spellings state one request.
    Rotate,
}

/// An operation on the session itself: never a turn of the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SessionOp {
    /// `/mode`: state the mode on the run's cell; bare shows it. `/approvals`
    /// states the same operation through the one-release alias, so the note is
    /// the switch's, not a second command's.
    Mode(ModeRequest),
    /// `/allow`: seed the session's grant store.
    Allow(Vec<String>),
    /// `/thinking`: whether the transcript shows reasoning.
    Thinking(Option<bool>),
    #[cfg(feature = "databases")]
    /// `/columns`: the wide-table column filter.
    Columns(Option<String>),
    /// `/reload`: re-read the configuration between turns.
    Reload,
    /// `/setup`: hand the terminal to the guided setup.
    Setup,
    /// `/start`, `/follow-up`, `/job …` and the seven one-release top-level
    /// spellings of its verbs: a job beside the session's own run, never
    /// inside it. The request carries the alias that stated it, for the note
    /// that alias owes once per session.
    Job(crate::slash::JobRequest),
    /// `/undo`: restore the files the last turn edited, from the run's own
    /// checkpoint taken before that turn. The adapter runs it through the one
    /// rewind operation (`chat::ops_rewind`), never inside a turn.
    Undo,
    /// `/rewind [<id>]`: the run's checkpoints listed newest first, or one of
    /// them restored — the same operation `/undo` and `saya job rewind` run.
    Rewind(RewindRequest),
    /// Bare `/continue`: send the paused turn's continuation message. The one
    /// session op that states a turn of the run: the adapter that owns the
    /// session performs it through the same send path a typed line uses
    /// (`chat::ops_continue`, `ChatSession::continue_turn`), and it refuses
    /// while a turn runs.
    ContinueTurn,
    /// `/init [<guidance>]`: the built-in prompt that drafts `AGENTS.md`, sent
    /// as an ordinary turn by the adapter that owns the session
    /// (`slash::init::request` states the prompt or the refusal).
    Init(String),
    /// `/review [<guidance>]`: the built-in review prompt, sent as a turn by
    /// the adapter that owns the session, under the read-only posture for that
    /// turn (`slash::review::request` states the prompt or the refusal).
    Review(String),
    /// `/work`: the running jobs and background helpers. The full-screen
    /// surface opens its drawer; the line surface prints the rows.
    Work,
    /// `/bg <task>`: a read-only explore helper in the background, through
    /// the run's one `RunWork`.
    Bg(String),
    /// `/stop <id|all>`: background helpers stopped at the user's word.
    Stop(crate::slash::StopTarget),
    /// `/exit`, `/quit`.
    Exit,
}

/// Something to read or maintain that is not the run: the shared operation a
/// command names, for the surface to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReadOp {
    #[cfg(feature = "databases")]
    /// `/connections` — the profiles this configuration knows.
    Connections,
    /// `/provider` bare — the provider in force.
    Provider,
    /// `/model` bare — the model in force.
    Model,
    /// `/privacy` bare — the data-sharing gate.
    Privacy,
    #[cfg(feature = "databases")]
    /// `/schema [refresh]` — the schema view, or a refresh of it.
    Schema { refresh: bool },
    #[cfg(feature = "databases")]
    /// `/sql <query>` — one bounded read-only statement.
    Sql(String),
    #[cfg(feature = "databases")]
    /// `/export …` — write the last result (or, for a `.md` destination,
    /// today's Markdown report). `/report` states the same read through its
    /// one-release alias.
    Export(ExportRequest),
    #[cfg(feature = "databases")]
    /// `/chart [type] [path]` — a chart of the last result.
    Chart(String),
    #[cfg(feature = "databases")]
    /// `/explain [sql]` — the statement's plan.
    Explain(String),
    /// `/status` — the one panel: five sections, built from the facts this
    /// session already holds and never from a probe.
    Status,
    /// One section of that panel, for the one-release aliases `/workspace`
    /// ([`Section::Workspace`]) and `/context` ([`Section::Instructions`]).
    StatusSection(Section),
    /// `/usage [--limit <usd>]` — this session's usage panel, and the ceiling
    /// the request states. Needs the runtime (the model's window) and the
    /// session's own books, so the surface performs it through
    /// [`crate::chat::usage_answer`].
    Usage(crate::slash::UsageRequest),
    /// `/sessions` — the saved-session listing (`/history` is its one-release
    /// alias, and states the same read).
    Sessions,
    /// `/sessions list` — the shared listing.
    SessionsList,
    /// `/sessions delete <id>` — the shared delete.
    SessionsDelete(String),
    /// `/sessions export [<path>] [--overwrite]` — the current session as a
    /// redacted Markdown file.
    SessionsExport(crate::slash::SessionsExportRequest),
    /// `/preferences …` — the worktree's project preferences.
    Preferences(PreferencesCommand),
    #[cfg(feature = "databases")]
    /// `/contracts <verb>` — the knowledge store: the one operation the
    /// deprecated spellings alias, plus the note they state.
    Contracts(crate::slash::ContractsRequest),
    #[cfg(feature = "databases")]
    /// `/investigation …` — saved investigations.
    Investigation(InvestigationCommand),
    /// `/runs [id]` — the run engine's own store.
    Runs(Option<String>),
    /// `/permissions` — one read-only view of what this session may do: the
    /// mode, the grant store, the deny list, the host lane and data sharing.
    /// `/grants` states the same read through its one-release alias.
    Permissions(PermissionsRequest),
    /// `/doctor` — the configuration check.
    Doctor,
    /// `/help [command]` — the help text.
    Help(Option<String>),
    /// `/tasks [clear]` — the session task list.
    Tasks(Option<String>),
    /// `/skills` — the skills this session loaded.
    Skills,
    /// `/notes …` — the session's own notes.
    Notes(NotesCommand),
    /// `/recovery …` — the session's per-edit recovery store.
    Recovery(RecoveryCommand),
}
