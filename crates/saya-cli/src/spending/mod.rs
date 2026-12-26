//! What model calls cost, and the limits the person set on it.
//!
//! Every provider this program builds goes through [`Payer::meter`]
//! (`agent::provider::build` takes a [`Payer`], so a call site cannot leave it
//! out). The metered provider checks the limits before a request leaves and
//! records what the call cost when it ends. Nothing else in the program does
//! either: a surface only shows what [`Spending::report`] says and what the
//! notices tell it.

mod calendar;
mod check;
mod estimate;
mod judge;
mod ledger;
mod ledger_thread;
mod limits;
mod meter;
mod meter_stream;
mod notice;
mod own;
mod policy;
mod price;
mod report;
pub(crate) mod settings;
pub(crate) mod words;

#[cfg(test)]
pub(crate) mod test_support;

use std::path::Path;
use std::sync::Arc;

use saya_agent::ChatProvider;
use saya_config::ResolvedAi;

pub(crate) use judge::{LimitKind, NEAR_PERCENT, Standing};
use ledger::Ledger;
pub(crate) use notice::{SpendingNotice, Trouble};
use policy::LivePolicy;
pub(crate) use policy::{Policy, Reload, Watched};
pub(crate) use report::{SpendingReport, SumReport};

/// What a call was for, as the record names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpendCall {
    Main,
    Review,
    Helper,
    /// A writing helper, which runs as a job of its own for a chat.
    Worker,
    Job,
    Learning,
    Compaction,
    Title,
    Probe,
}

impl SpendCall {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Review => "review",
            Self::Helper => "helper",
            Self::Worker => "worker",
            Self::Job => "job",
            Self::Learning => "learning",
            Self::Compaction => "compaction",
            Self::Title => "title",
            Self::Probe => "probe",
        }
    }
}

/// Whose call it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PaidBy {
    /// A chat, by id: its calls count into the chat, the day and the month.
    Chat(String),
    /// A job no chat started: the day and the month, and its own ceiling
    /// (`[limits.job] max_cost_usd`), never a chat's limit.
    Job(String),
    /// Neither, as a setup probe: the day and the month.
    Nobody,
}

impl PaidBy {
    fn id(&self) -> &str {
        match self {
            Self::Chat(id) | Self::Job(id) => id,
            Self::Nobody => "",
        }
    }

    /// The chat whose limit applies.
    fn chat(&self) -> Option<&str> {
        match self {
            Self::Chat(id) => Some(id),
            _ => None,
        }
    }
}

/// One configuration's hold on the record and the limits. The default meters
/// nothing: it is what a runtime a test writes by hand has; every loaded one
/// has a real one.
#[derive(Clone, Default)]
pub(crate) struct Spending(Option<Arc<Inner>>);

struct Inner {
    ledger: Arc<Ledger>,
    policy: LivePolicy,
}

impl Spending {
    /// The record at `path`, shared by every configuration of this process
    /// that names it, or one in memory for `None`, under `policy` and the limits
    /// of the `spending.toml` at `file`. `reload` reads `policy` again when one
    /// of `watched` changes.
    pub(crate) fn at(
        path: Option<&Path>,
        policy: Policy,
        (watched, reload): (Watched, Reload),
        file: &Path,
    ) -> Self {
        Self(Some(Arc::new(Inner {
            ledger: path.map_or_else(ledger::in_memory, ledger::shared),
            policy: LivePolicy::new(policy, watched, reload, file),
        })))
    }

    #[cfg(test)]
    pub(crate) fn is_on(&self) -> bool {
        self.0.is_some()
    }

    /// Who pays for the calls of one provider.
    pub(crate) fn payer(&self, by: PaidBy, call: SpendCall) -> Payer {
        Payer {
            spending: self.clone(),
            by,
            call,
            worker: None,
        }
    }

    /// The limit `chat` was given for this run of the program (`/usage
    /// --limit`), over the configured one.
    pub(crate) fn set_chat_limit(&self, chat: &str, micros: u64) {
        if let Some(inner) = &self.0 {
            inner.ledger.set_chat_limit(chat, micros);
        }
    }

    /// `chat` is open: `voice` says what there is to say about its spending.
    /// The newest voice of a chat replaces the one before it.
    pub(crate) fn chat_opened(&self, chat: &str, voice: Option<notice::Voice>) {
        if let Some(inner) = &self.0 {
            inner.ledger.opened(chat);
            if let Some(voice) = voice {
                inner.ledger.voices.set(chat, voice);
            }
        }
    }

    /// The limits in force for `by` now.
    fn limits(&self, by: &PaidBy) -> limits::Limits {
        let Some(inner) = &self.0 else {
            return limits::Limits::default();
        };
        let policy = inner.policy.current();
        limits::Limits {
            chat: by.chat().and_then(|chat| {
                let own = inner.ledger.chat_limit(chat);
                own.or(policy.chat)
            }),
            day: policy.day,
            month: policy.month,
        }
    }
}

/// Who pays for one provider's calls, and what they are for.
#[derive(Clone)]
pub(crate) struct Payer {
    spending: Spending,
    by: PaidBy,
    call: SpendCall,
    /// The helper whose calls these are, when a stop of its own is to be told
    /// from its run's.
    worker: Option<String>,
}

impl Payer {
    /// The same payer for one helper of a job.
    pub(crate) fn for_worker(&self, job: &str, agent: &str) -> Self {
        Self {
            worker: Some(format!("{job}\n{agent}")),
            ..self.clone()
        }
    }

    /// The limit that stopped this helper, taken once: what it was then, also
    /// when it has been raised since.
    pub(crate) fn take_stop(&self) -> Option<saya_agent::SpendingStop> {
        let inner = self.spending.0.as_ref()?;
        inner.ledger.stops.take(self.worker.as_deref()?)
    }

    /// The same payer for calls of another kind.
    pub(crate) fn for_call(&self, call: SpendCall) -> Self {
        Self {
            call,
            ..self.clone()
        }
    }

    /// `provider`, checked before every request and recorded after it.
    pub(crate) fn meter(
        self,
        provider: Box<dyn ChatProvider>,
        ai: &ResolvedAi,
    ) -> Box<dyn ChatProvider> {
        match &self.spending.0 {
            None => provider,
            Some(_) => Box::new(meter::Metered::new(provider, self, ai)),
        }
    }
}

/// The record's file name.
pub(crate) const RECORD_FILE: &str = "spending.sqlite3";

/// Where this user's record is: beside the state store.
pub(crate) fn record_path() -> std::path::PathBuf {
    crate::state_path::state_db_path().with_file_name(RECORD_FILE)
}

/// Takes the ids of deleted chats out of the record at `path`; what they cost
/// stays in its day and month. `false` when it could not be done and is to be
/// tried again.
pub(crate) fn forget_chats(path: &Path, chats: &[String]) -> bool {
    ledger::shared(path).forget(chats)
}

/// The same for an id that names nothing else any more. `true` when the record
/// had it, and has it no longer.
pub(crate) fn forget_left(id: &str) -> bool {
    let path = record_path();
    if !path.exists() {
        return false;
    }
    let ledger = ledger::shared(&path);
    let held = ledger.read(calendar::today(), Some(id)).totals.chat.calls > 0;
    held && ledger.forget(&[id.to_owned()])
}

/// Writes what the last calls left to write: called once, as the process ends.
pub(crate) fn settle() {
    ledger::settle_all(std::time::Duration::from_secs(3));
}
