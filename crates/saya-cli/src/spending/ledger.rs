//! The one door to the spending record of this process.
//!
//! The record is owned by a thread of its own: a call that is dropped half-way
//! can still be written from a destructor, and no surface's runtime waits on
//! the disk. Every configuration that names the same file shares it.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use saya_store::{SpendingDay, SpendingEntry, SpendingTotals, UnpricedModel};

use super::ledger_thread::{Ask, Gone, run};
use super::notice::{Trouble, Voices};
use crate::commands::saved_sessions;

/// What the record answered, with everything this process still holds in
/// memory counted in.
#[derive(Debug, Clone, Default)]
pub(super) struct Answer {
    pub(super) totals: SpendingTotals,
    pub(super) unpriced: Vec<UnpricedModel>,
    pub(super) trouble: Option<Trouble>,
}

impl Answer {
    /// The thread is gone: nothing is known, and that is said.
    fn lost() -> Self {
        Self {
            trouble: Some(Trouble::Unread),
            ..Self::default()
        }
    }
}

pub(super) struct Ledger {
    path: Option<PathBuf>,
    gone: Gone,
    thread: OnceLock<Sender<Ask>>,
    chat_limits: Mutex<HashMap<String, u64>>,
    pub(super) voices: Voices,
    pub(super) stops: Stops,
}

/// The limit each helper that is ending was stopped by, until its end is told.
#[derive(Default)]
pub(super) struct Stops(Mutex<HashMap<String, saya_agent::SpendingStop>>);

impl Stops {
    pub(super) fn keep(&self, worker: &str, stop: &saya_agent::SpendingStop) {
        let mut stops = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        stops.insert(worker.to_owned(), stop.clone());
    }

    pub(super) fn take(&self, worker: &str) -> Option<saya_agent::SpendingStop> {
        let mut stops = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        stops.remove(worker)
    }
}

static LEDGERS: Mutex<BTreeMap<PathBuf, Arc<Ledger>>> = Mutex::new(BTreeMap::new());

pub(super) fn shared(path: &Path) -> Arc<Ledger> {
    let mut ledgers = LEDGERS.lock().unwrap_or_else(PoisonError::into_inner);
    let ledger = ledgers
        .entry(path.to_owned())
        .or_insert_with(|| Arc::new(Ledger::new(Some(path.to_owned()), saved_sessions::gone)));
    Arc::clone(ledger)
}

/// A ledger with no file: it counts for as long as it is held.
pub(super) fn in_memory() -> Arc<Ledger> {
    Arc::new(Ledger::new(None, |_| Vec::new()))
}

impl Ledger {
    fn new(path: Option<PathBuf>, gone: Gone) -> Self {
        Self {
            path,
            gone,
            thread: OnceLock::new(),
            chat_limits: Mutex::default(),
            voices: Voices::default(),
            stops: Stops::default(),
        }
    }

    /// The thread, started by the first call that needs it: a command that
    /// asks no model opens nothing.
    fn send(&self, ask: Ask) {
        let thread = self.thread.get_or_init(|| {
            let (sender, asks) = channel();
            let (path, gone) = (self.path.clone(), self.gone);
            // A thread that cannot start drops the receiver, and every ask is
            // then answered as lost.
            let _ = std::thread::Builder::new()
                .name("spending".into())
                .spawn(move || run(path, gone, asks));
            sender
        });
        let _ = thread.send(ask);
    }

    async fn asked(&self, ask: impl FnOnce(Box<dyn FnOnce(Answer) + Send>) -> Ask) -> Answer {
        let (sender, answer) = tokio::sync::oneshot::channel();
        // Sent before the first wait: a caller dropped while it waits has
        // still written its call down.
        self.send(ask(Box::new(move |answer| {
            let _ = sender.send(answer);
        })));
        answer.await.unwrap_or_else(|_| Answer::lost())
    }

    /// The sums a limit is compared with.
    pub(super) async fn totals(&self, day: SpendingDay, chat: Option<&str>) -> Answer {
        let chat = chat.map(str::to_owned);
        self.asked(|reply| Ask::Totals { day, chat, reply }).await
    }

    /// Records one call and answers the sums after it.
    pub(super) async fn add(&self, entry: SpendingEntry) -> Answer {
        self.asked(|reply| Ask::Add { entry, reply }).await
    }

    /// Records one call whose caller is gone; `then` is told the sums after it,
    /// on the record's own thread.
    pub(super) fn add_detached(
        &self,
        entry: SpendingEntry,
        then: impl FnOnce(Answer) + Send + 'static,
    ) {
        let reply: Box<dyn FnOnce(Answer) + Send> = Box::new(then);
        self.send(Ask::Add { entry, reply });
    }

    /// The same sums and the models without a price, for a caller that is not
    /// on a runtime. Waits a bounded time.
    pub(super) fn read(&self, day: SpendingDay, chat: Option<&str>) -> Answer {
        let (sender, answer) = channel();
        self.send(Ask::Read {
            day,
            chat: chat.map(str::to_owned),
            reply: Box::new(move |answer| {
                let _ = sender.send(answer);
            }),
        });
        answer
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|_| Answer::lost())
    }

    /// Takes deleted chats out of everything that names one. `false` when the
    /// file still may.
    pub(super) fn forget(&self, chats: &[String]) -> bool {
        self.chat_limits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|chat, _| !chats.contains(chat));
        self.voices.forget(chats);
        let (reply, done) = channel();
        self.send(Ask::Forget {
            chats: chats.to_vec(),
            reply,
        });
        done.recv_timeout(Duration::from_secs(10)).unwrap_or(false)
    }

    pub(super) fn opened(&self, chat: &str) {
        self.send(Ask::Opened(chat.to_owned()));
    }

    pub(super) fn set_chat_limit(&self, chat: &str, micros: u64) {
        self.chat_limits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(chat.to_owned(), micros);
    }

    pub(super) fn chat_limit(&self, chat: &str) -> Option<u64> {
        self.chat_limits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .copied()
    }
}

/// Waits, at most `limit` in all, until every open record has written what it
/// was given.
pub(super) fn settle_all(limit: Duration) {
    let until = Instant::now() + limit;
    let open: Vec<Arc<Ledger>> = LEDGERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .values()
        .filter(|ledger| ledger.thread.get().is_some())
        .cloned()
        .collect();
    for ledger in open {
        let (sender, done) = channel();
        ledger.send(Ask::Settle(sender));
        let _ = done.recv_timeout(until.saturating_duration_since(Instant::now()));
    }
}

#[cfg(test)]
#[path = "ledger_tests.rs"]
mod tests;
