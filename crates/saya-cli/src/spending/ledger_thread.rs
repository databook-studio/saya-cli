//! The thread that owns the record: it writes, sums, and keeps what could not
//! be written, which still counts.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use saya_store::{
    SpendingDay, SpendingEntry, SpendingStore, SpendingSum, SpendingTotals, StoreError,
};

use super::ledger::Answer;
use super::notice::Trouble;
use super::own::{Own, file_at};

/// The longest one open may take, and the pause before the next try.
const OPEN_LIMIT: Duration = Duration::from_secs(3);
const OPEN_PAUSE: Duration = Duration::from_secs(10);
/// Calls kept apart while they cannot be written; beyond it, amounts of the
/// same kind are added together.
const MAX_UNSAVED: usize = 10_000;
/// Refusals one round of writing puts up with, so a full disk is not asked once
/// for every call that is held.
const MAX_REFUSALS: usize = 8;
/// The models without a price that one answer names.
const UNPRICED_SHOWN: u32 = 20;

/// The most ids that are looked up once a day.
const IDLE_LOOKED_UP: u32 = 10_000;

/// Which of these ids name no chat and no job any more.
pub(super) type Gone = fn(Vec<String>) -> Vec<String>;
type Reply = Box<dyn FnOnce(Answer) + Send>;

pub(super) enum Ask {
    Totals {
        day: SpendingDay,
        chat: Option<String>,
        reply: Reply,
    },
    Add {
        entry: SpendingEntry,
        reply: Reply,
    },
    Read {
        day: SpendingDay,
        chat: Option<String>,
        reply: Reply,
    },
    /// The chats are deleted; answers whether the record holds none of them.
    Forget {
        chats: Vec<String>,
        reply: Sender<bool>,
    },
    Opened(String),
    Settle(Sender<()>),
}

pub(super) fn run(path: Option<PathBuf>, gone: Gone, asks: Receiver<Ask>) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let mut keeper = Keeper::new(path, gone);
    while let Ok(ask) = asks.recv() {
        runtime.block_on(keeper.answer(ask));
    }
}

/// The last sums that were read, for when they cannot be.
#[derive(Default)]
struct Known {
    day: Option<(SpendingDay, SpendingSum)>,
    month: Option<(String, SpendingSum)>,
    chats: HashMap<String, SpendingSum>,
}

struct Keeper {
    path: Option<PathBuf>,
    gone: Gone,
    store: Option<SpendingStore>,
    /// The file `store` was opened on.
    file: Option<(u64, u64)>,
    /// What this process wrote, for a file that is gone.
    own: Own,
    /// The file was gone and is made again: since the program started, and
    /// whether `own` is still to be written into it.
    remade: bool,
    restoring: bool,
    /// Why the record could not be opened, and when it was last tried.
    failed: Option<(StoreError, Instant)>,
    /// What could not be written yet, the newest first and the refused last.
    unsaved: VecDeque<SpendingEntry>,
    known: Known,
    /// Deleted chats: a call of theirs that ends later names none.
    forgotten: HashSet<String>,
    pruned: Option<SpendingDay>,
}

impl Keeper {
    fn new(path: Option<PathBuf>, gone: Gone) -> Self {
        Self {
            path,
            gone,
            store: None,
            file: None,
            own: Own::default(),
            remade: false,
            restoring: false,
            failed: None,
            unsaved: VecDeque::new(),
            known: Known::default(),
            forgotten: HashSet::new(),
            pruned: None,
        }
    }

    async fn answer(&mut self, ask: Ask) {
        match ask {
            Ask::Totals { day, chat, reply } => {
                reply(self.totals(&day, chat.as_deref()).await);
            }
            Ask::Add { entry, reply } => {
                let (day, chat) = (entry.day.clone(), entry.chat.clone());
                self.keep(entry);
                self.write().await;
                self.prune(&day).await;
                reply(self.totals(&day, Some(&chat)).await);
            }
            Ask::Read { day, chat, reply } => {
                let mut answer = self.totals(&day, chat.as_deref()).await;
                if let Some(store) = &self.store {
                    let found = store.unpriced(&day, UNPRICED_SHOWN).await;
                    answer.unpriced = found.unwrap_or_default();
                }
                reply(answer);
            }
            Ask::Forget { chats, reply } => {
                let _ = reply.send(self.forget(chats).await);
            }
            Ask::Opened(chat) => {
                self.forgotten.remove(&chat);
                if let Some(store) = self.store().await {
                    let _ = store.opened(&chat).await;
                }
            }
            Ask::Settle(done) => {
                self.failed = None;
                // The last chance: every held call is tried once.
                for _ in 0..=self.unsaved.len() / MAX_REFUSALS {
                    if !self.write().await {
                        break;
                    }
                }
                let _ = done.send(());
            }
        }
    }

    /// The open record, or `None` while it cannot be opened.
    async fn store(&mut self) -> Option<&SpendingStore> {
        let path = self.path.clone()?;
        if self.store.is_some() && file_at(&path) != self.file {
            // Deleted, or another one in its place: what is written into the
            // open file would be gone with it. It is closed first, because its
            // log has the name the new one's gets.
            if let Some(store) = self.store.take() {
                store.close().await;
            }
            self.failed = None;
            self.remade = true;
            self.restoring = true;
        }
        if self.store.is_none() {
            let waiting = (self.failed.as_ref()).is_some_and(|(_, at)| at.elapsed() < OPEN_PAUSE);
            if waiting {
                return None;
            }
            let opening = tokio::time::timeout(OPEN_LIMIT, SpendingStore::open(&path));
            match opening.await.unwrap_or(Err(StoreError::Unavailable)) {
                Ok(store) => {
                    self.store = Some(store);
                    self.file = file_at(&path);
                    self.failed = None;
                }
                Err(error) => self.failed = Some((error, Instant::now())),
            }
        }
        if self.restoring
            && let Some(store) = &self.store
        {
            self.restoring = !restored(store, &self.own).await;
        }
        self.store.as_ref()
    }

    async fn forget(&mut self, chats: Vec<String>) -> bool {
        for entry in &mut self.unsaved {
            if chats.contains(&entry.chat) {
                entry.chat.clear();
            }
        }
        for chat in &chats {
            self.known.chats.remove(chat);
        }
        self.own.forget(&chats);
        self.forgotten.extend(chats.iter().cloned());
        // A program that never spent has no record to clean, and makes none.
        let exists = self.path.as_ref().is_some_and(|path| path.exists());
        if self.store.is_none() && !exists {
            return true;
        }
        self.failed = None;
        match self.store().await {
            Some(store) => store.forget(&chats).await.is_ok(),
            None => false,
        }
    }

    fn keep(&mut self, mut entry: SpendingEntry) {
        if self.forgotten.contains(&entry.chat) {
            entry.chat.clear();
        }
        if self.unsaved.len() >= MAX_UNSAVED {
            let alike = self.unsaved.iter_mut().find(|held| {
                held.day == entry.day
                    && held.chat == entry.chat
                    && held.model == entry.model
                    && held.provider == entry.provider
                    && held.basis == entry.basis
            });
            if let Some(held) = alike {
                held.micros = held.micros.saturating_add(entry.micros);
                held.input_tokens = held.input_tokens.saturating_add(entry.input_tokens);
                held.output_tokens = held.output_tokens.saturating_add(entry.output_tokens);
                return;
            }
        }
        self.unsaved.push_front(entry);
    }

    /// Writes what is held, one round. A refusal may be about one call and
    /// last, or about the disk; the store cannot tell them apart. So a refused
    /// call goes behind the others and is tried again in a later round: it holds
    /// up none of them, and it counts all the while. `false` when another round
    /// would not get further now.
    async fn write(&mut self) -> bool {
        if self.unsaved.is_empty() || self.store().await.is_none() {
            return false;
        }
        let Some(store) = self.store.as_ref() else {
            return false;
        };
        let mut refusals = 0;
        for _ in 0..self.unsaved.len() {
            let Some(entry) = self.unsaved.pop_front() else {
                break;
            };
            let Err(error) = store.add(&entry).await else {
                self.own.note(&entry);
                continue;
            };
            self.unsaved.push_back(entry);
            // Another process is writing: every other call would wait too.
            if error == StoreError::Unavailable {
                return false;
            }
            refusals += 1;
            if refusals == MAX_REFUSALS {
                break;
            }
        }
        !self.unsaved.is_empty()
    }

    /// Once when the program starts to spend, and once a day: old days go, and
    /// so do the ids an older version left of what it deleted.
    async fn prune(&mut self, day: &SpendingDay) {
        if self.pruned.as_ref() == Some(day) {
            return;
        }
        let Some(store) = &self.store else { return };
        if store.prune(day).await.is_err() {
            return;
        }
        self.pruned = Some(day.clone());
        let idle = store.idle(day, IDLE_LOOKED_UP).await.unwrap_or_default();
        if idle.is_empty() {
            return;
        }
        let gone = (self.gone)(idle);
        if !gone.is_empty() && store.forget(&gone).await.is_ok() {
            self.own.forget(&gone);
            self.known.chats.retain(|chat, _| !gone.contains(chat));
        }
    }

    async fn totals(&mut self, day: &SpendingDay, chat: Option<&str>) -> Answer {
        let read = match self.store().await {
            Some(store) => store.totals(day, chat).await.ok(),
            None => None,
        };
        let mut totals = match &read {
            Some(totals) => {
                self.known.day = Some((day.clone(), totals.day));
                self.known.month = Some((day.month().to_owned(), totals.month));
                if let Some(chat) = chat {
                    self.known.chats.insert(chat.to_owned(), totals.chat);
                }
                *totals
            }
            None => self.last_known(day, chat),
        };
        for entry in &self.unsaved {
            let (basis, micros) = (entry.basis, entry.micros);
            if entry.day == *day {
                totals.day.count(basis, 1, micros);
            }
            if entry.day.month() == day.month() {
                totals.month.count(basis, 1, micros);
            }
            if chat == Some(entry.chat.as_str()) {
                totals.chat.count(basis, 1, micros);
            }
        }
        let trouble = match (&self.failed, read.is_some()) {
            (Some((StoreError::VersionUnsupported, _)), _) => Some(Trouble::Newer),
            _ if !self.unsaved.is_empty() || self.restoring => Some(Trouble::Unsaved),
            (_, false) => Some(Trouble::Unread),
            _ if self.remade => Some(Trouble::Remade),
            _ => None,
        };
        Answer {
            totals,
            unpriced: Vec::new(),
            trouble,
        }
    }

    fn last_known(&self, day: &SpendingDay, chat: Option<&str>) -> SpendingTotals {
        let known = &self.known;
        SpendingTotals {
            day: (known.day.as_ref())
                .filter(|(known, _)| known == day)
                .map_or_else(SpendingSum::default, |(_, sum)| *sum),
            month: (known.month.as_ref())
                .filter(|(month, _)| month == day.month())
                .map_or_else(SpendingSum::default, |(_, sum)| *sum),
            chat: chat
                .and_then(|chat| known.chats.get(chat).copied())
                .unwrap_or_default(),
        }
    }
}

/// Brings a record that was made again up to what this process spent. `false`
/// when some of it could not be written, and is to be tried again.
async fn restored(store: &SpendingStore, own: &Own) -> bool {
    for (entry, calls) in own.rows() {
        if store.at_least(entry, calls).await.is_err() {
            return false;
        }
    }
    true
}
