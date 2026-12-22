//! Finished background helpers' results, queued for the loop's next safe point.
//!
//! The surface pushes a result when a helper ends; the loop reads the queue at
//! the same boundary as the steering mailbox and puts each result into the
//! conversation as untrusted input. A result is reported delivered only once a
//! request carrying it was accepted, so a run that stops first leaves it queued
//! for the next one. No authority travels here.
use crate::ChatMessage;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// How many results the queue holds. A ninth replaces the oldest with a notice.
pub const MAX_BACKGROUND_RESULTS: usize = 8;
/// What a header adds for a result queued before the files were rewound.
const REWOUND: &str = " \u{b7} files were rewound since this ran";
/// Drop notices kept at most: the queue stays bounded whatever arrives.
const MAX_DROP_NOTICES: usize = 8;

/// How a background helper ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundOutcome {
    Done,
    Failed,
}

impl BackgroundOutcome {
    const fn label(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }
}

/// One finished helper: who it was and its already redacted, capped summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundResult {
    pub agent: String,
    pub kind: String,
    pub outcome: BackgroundOutcome,
    pub body: String,
}

#[derive(Debug)]
enum Entry {
    Result(BackgroundResult),
    /// A result the queue had no room for: only its helper's name is kept
    /// (empty for a check notice).
    Dropped(String),
    /// A check notice, already headed: delivered verbatim.
    Check(String),
}

impl Entry {
    const fn is_result(&self) -> bool {
        matches!(self, Self::Result(_) | Self::Check(_))
    }
}

#[derive(Debug, Default)]
struct State {
    entries: VecDeque<Entry>,
    /// Entries before this index are already in the conversation.
    read: usize,
    /// Entries placed in the conversation that no accepted request carried yet.
    unconfirmed: usize,
    /// The turn the surface says the loop is on, for the header line.
    turn: u64,
    /// Entries before this index were queued before the working files were
    /// last rewound: their header says so when they are read.
    rewound: usize,
}

/// The shared queue: the surface holds one handle, the loop another.
#[derive(Debug, Clone, Default)]
pub struct BackgroundResults(Arc<Mutex<State>>);

impl BackgroundResults {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// States the turn number the next delivery is read at.
    pub fn set_turn(&self, turn: u64) {
        self.lock().turn = turn;
    }

    /// Queues one result. Past [`MAX_BACKGROUND_RESULTS`] the oldest result is
    /// replaced, in place, by a notice naming its helper.
    pub fn push(&self, result: BackgroundResult) {
        self.push_entry(Entry::Result(result));
    }

    fn push_entry(&self, entry: Entry) {
        let mut state = self.lock();
        let results = state
            .entries
            .iter()
            .filter(|entry| entry.is_result())
            .count();
        if results >= MAX_BACKGROUND_RESULTS
            && let Some(at) = state.entries.iter().position(Entry::is_result)
            && let Some(old) = state.entries.remove(at)
        {
            let name = match old {
                Entry::Result(old) => old.agent,
                _ => String::new(),
            };
            state.entries.insert(at, Entry::Dropped(name));
            let notices = state.entries.len() - results;
            if notices > MAX_DROP_NOTICES
                && let Some(first) = state.entries.iter().position(|entry| !entry.is_result())
            {
                state.entries.remove(first);
                if first < state.rewound {
                    state.rewound -= 1;
                }
                if first < state.read {
                    state.read -= 1;
                    state.unconfirmed = state.unconfirmed.min(state.read);
                }
            }
        }
        state.entries.push_back(entry);
    }

    /// Queues a message for the model, already headed, delivered verbatim at the
    /// next safe point like a result and bounded the same way: a message from a
    /// worker to the lead.
    pub fn push_note(&self, text: String) {
        self.push_entry(Entry::Check(text));
    }

    /// Queues a check notice, subject to the same bound as a result.
    pub(super) fn push_check(&self, text: String) {
        self.push_entry(Entry::Check(text));
    }

    /// States that the working files were rewound: every entry queued so far
    /// says so in its header when it is read, because what its helper saw is
    /// no longer what is on disk. Entries pushed afterwards are untouched.
    pub fn mark_rewound(&self) {
        let mut state = self.lock();
        state.rewound = state.entries.len();
    }

    /// Entries queued, delivered or not.
    pub fn len(&self) -> usize {
        self.lock().entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().entries.is_empty()
    }

    /// Whether an entry is waiting for the loop's next boundary.
    pub fn has_unread(&self) -> bool {
        let state = self.lock();
        state.read < state.entries.len()
    }

    /// Starts a run: whatever an earlier run put in a conversation that no
    /// accepted request carried is unread again.
    pub fn reclaim(&self) {
        let mut state = self.lock();
        state.read = 0;
        state.unconfirmed = 0;
    }

    /// Puts every unread entry into `messages` as untrusted user input and
    /// returns how many. They stay queued until [`Self::confirm`].
    pub fn deliver(&self, messages: &mut Vec<ChatMessage>) -> u32 {
        let mut state = self.lock();
        let turn = state.turn;
        let mut delivered = 0_u32;
        for (at, entry) in state.entries.iter().enumerate().skip(state.read) {
            let text = match entry {
                Entry::Result(result) => format!(
                    "[background helper {} \u{b7} {} \u{b7} {} \u{b7} read at turn {turn}{}]\n{}",
                    result.agent,
                    result.kind,
                    result.outcome.label(),
                    if at < state.rewound { REWOUND } else { "" },
                    result.body
                ),
                Entry::Check(text) => text.clone(),
                Entry::Dropped(agent) if agent.is_empty() => "[check result dropped]".to_owned(),
                Entry::Dropped(agent) => {
                    format!("[background helper {agent} \u{b7} result dropped, see the panel]")
                }
            };
            messages.push(ChatMessage::text("user", text));
            delivered += 1;
        }
        state.read = state.entries.len();
        state.unconfirmed += delivered as usize;
        delivered
    }

    /// An accepted request carries what [`Self::deliver`] placed: remove it and
    /// return how many entries that was.
    pub fn confirm(&self) -> u32 {
        let mut state = self.lock();
        let count = state.unconfirmed.min(state.entries.len());
        state.entries.drain(..count);
        state.read = state.read.saturating_sub(count);
        state.rewound = state.rewound.saturating_sub(count);
        state.unconfirmed = 0;
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// Drops everything queued, returning how many entries were dropped.
    pub fn clear(&self) -> usize {
        let mut state = self.lock();
        let count = state.entries.len();
        state.entries.clear();
        state.read = 0;
        state.rewound = 0;
        state.unconfirmed = 0;
        count
    }
}

#[cfg(test)]
#[path = "background_results_tests.rs"]
mod tests;
