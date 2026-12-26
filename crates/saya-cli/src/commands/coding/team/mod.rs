//! The session's team: the lead and its background workers, and the messages
//! between them. In memory for the session, shared by the model's team tools,
//! the `/job` verbs and the editor protocol, so one operation answers each
//! action whoever asks.
//!
//! The lead is the session's own run; a worker is a background helper (a
//! reader in the session, a writer in a checkout of its own). Messages are
//! delivered at the recipient's next step: a worker's through its mailbox, the
//! lead's with the next turn's input, never by waking an idle lead.

mod hub;
mod hub_notes;
mod mail;
mod notes;
mod ops;
mod review;
mod send;
mod usage_sink;
mod view;

pub(crate) use hub::{TeamHub, TeamLink};
pub(crate) use mail::WorkerMail;
pub(crate) use notes::{OPEN_ISSUES_INSTRUCTION, note_call, open_issues};
pub(crate) use ops::Action;
#[cfg(all(test, unix))]
pub(crate) use ops::ControlError;
pub(crate) use review::WorkerReview;
pub(crate) use send::SendError;
pub(crate) use usage_sink::UsageSink;

/// The newest messages the log keeps.
pub(crate) const MAX_KEPT_MESSAGES: usize = 200;
/// The messages one worker may send in a run, and the most it may be sent.
pub(crate) const MAX_SENDS: usize = 32;
/// The longest message, in bytes.
pub(crate) const MAX_TEXT_BYTES: usize = 2048;
/// The longest step, in characters.
pub(crate) const STEP_CHARS: usize = 120;
/// The most files a worker names.
pub(crate) const MAX_FILES: usize = 20;
/// The most tests and open issues a worker's result tail names.
pub(crate) const MAX_TAIL_ITEMS: usize = 5;
/// The most workers the team keeps: past it the oldest finished ones are
/// forgotten (a live one never is).
pub(crate) const MAX_WORKERS: usize = 64;
/// The recipient and sender name of the session's own run.
pub(crate) const LEAD: &str = "lead";
/// The sender name of the person.
pub(crate) const USER: &str = "user";

/// How one worker stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Running,
    WaitingApproval,
    Paused,
    Done,
    Failed,
    Cancelled,
}

impl Status {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::WaitingApproval => "waiting_approval",
            Self::Paused => "paused",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Whether the worker still works (or waits to).
    pub(crate) fn is_live(self) -> bool {
        !matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

/// What a finished worker reports beyond its answer: the files it changed, the
/// test commands it ran and what it left open, each bounded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tail {
    pub(crate) files: Vec<String>,
    pub(crate) tests: Vec<String>,
    pub(crate) open: Vec<String>,
}

/// One worker as a surface reads it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WorkerView {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) facts: super::HelperFacts,
    pub(crate) status: Status,
    pub(crate) step: Option<String>,
    pub(crate) files: Vec<String>,
    pub(crate) elapsed_ms: u64,
    pub(crate) has_changes: bool,
    /// The session's change counter when this was read: a reader keeps the
    /// highest it has seen per worker.
    pub(crate) seq: u64,
    /// Input and output tokens the worker's provider reported, summed; `None`
    /// while it has reported none.
    pub(crate) tokens: Option<(u64, u64)>,
    pub(crate) tail: Option<Tail>,
    /// The cost it stopped on, when that ended it.
    pub(crate) cost_stop: Option<super::CostStop>,
}

/// One message of the log. `from` and `to` are worker ids, `lead` or `user`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Message {
    pub(crate) id: String,
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) text: String,
    /// RFC 3339.
    pub(crate) at: String,
}

/// A surface's view of the team: told after every change to a worker and every
/// message. Called from the run's own tasks, so a method only hands the fact
/// on: it must not wait.
pub(crate) trait TeamListener: Send + Sync {
    fn worker(&self, view: &WorkerView);
    fn message(&self, message: &Message);
}

#[cfg(test)]
#[path = "hub_fixture.rs"]
mod hub_fixture;

#[cfg(test)]
#[path = "hub_send_tests.rs"]
mod hub_send_tests;

#[cfg(test)]
#[path = "hub_tests.rs"]
mod hub_tests;

#[cfg(test)]
#[path = "hub_seq_tests.rs"]
mod hub_seq_tests;

#[cfg(test)]
#[path = "notes_tests.rs"]
mod notes_tests;

#[cfg(all(test, unix))]
#[path = "ops_tests.rs"]
mod ops_tests;

#[cfg(all(test, unix))]
#[path = "ops_verbs_tests.rs"]
mod ops_verbs_tests;

#[cfg(all(test, unix))]
#[path = "notice_tests.rs"]
mod notice_tests;

#[cfg(all(test, unix))]
#[path = "ops_control_tests.rs"]
mod ops_control_tests;

#[cfg(all(test, unix))]
#[path = "review_tests.rs"]
mod review_tests;
