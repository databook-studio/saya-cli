//! What the person themself typed in this session: prompts, steers and their
//! own answers to questions. Never file, web, command or attached content.
//! `remember` saves a choice only when the words it quotes are here, and leaves
//! what it saved here for the surface to take.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use saya_store::Added;

use super::polarity::{self, Sentences};
use super::{cues, wording};

/// The most entries, and bytes of them, the log holds; the oldest go first.
const MAX_ENTRIES: usize = 200;
const MAX_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    /// What the user wrote or picked: the only words a quote may come from.
    said: Sentences,
    /// What a saved line may be made of: the words, and for an answer the
    /// question it answers.
    basis: String,
    answer: bool,
}

#[derive(Debug, Default)]
struct Log {
    entries: VecDeque<Entry>,
    bytes: usize,
    cued: bool,
    saved: Option<Added>,
}

#[derive(Debug, Default)]
pub(crate) struct TypedWords(Mutex<Log>);

/// Half the log's bound each, so the newest entry always fits.
fn sentences(text: &str) -> Sentences {
    Sentences::of(text, MAX_BYTES / 2)
}

/// Lowercased, with every run of whitespace one space.
fn normalised(text: &str) -> String {
    sentences(text).words
}

/// One place a quote was typed, and what a line quoting it must keep to.
#[derive(Debug, Clone)]
pub(super) struct Found {
    basis: String,
    /// The answer quoted, when it answered a question.
    answer: Option<String>,
    negated: bool,
}

/// Why a line may not be saved on the strength of a quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unfit {
    Wording,
    Polarity,
}

impl Found {
    pub(super) fn carries(&self, line: &str) -> Result<(), Unfit> {
        let held = |answer: &String| wording::answers(line, answer);
        if !wording::made_of(line, &self.basis) || !self.answer.as_ref().is_none_or(held) {
            // A no that was dropped is the clearer thing to say.
            return Err(match self.negated && !polarity::negates(line) {
                true => Unfit::Polarity,
                false => Unfit::Wording,
            });
        }
        match polarity::negates(line) == self.negated {
            true => Ok(()),
            false => Err(Unfit::Polarity),
        }
    }
}

/// Whether `quote` is at least 3 words or 12 characters long.
pub(super) fn long_enough(quote: &str) -> bool {
    let quote = normalised(quote);
    wording::tokens(&quote).len() >= 3 || quote.chars().count() >= 12
}

impl TypedWords {
    fn log(&self) -> MutexGuard<'_, Log> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self, entry: Entry, cued: bool) {
        if entry.said.words.is_empty() {
            return;
        }
        let mut log = self.log();
        log.cued |= cued;
        log.bytes += entry.said.words.len() + entry.basis.len();
        log.entries.push_back(entry);
        while log.entries.len() > MAX_ENTRIES || log.bytes > MAX_BYTES {
            let Some(old) = log.entries.pop_front() else {
                break;
            };
            log.bytes -= old.said.words.len() + old.basis.len();
        }
    }

    /// A prompt or a steer.
    pub(crate) fn record(&self, text: &str) {
        let said = sentences(text);
        let entry = Entry {
            basis: said.words.clone(),
            said,
            answer: false,
        };
        self.push(entry, cues::cued(text));
    }

    /// An answered question, picked or typed. It is a choice whatever it says.
    pub(crate) fn record_answer(&self, question: &str, answer: &str) {
        let said = sentences(answer);
        let basis = normalised(&format!("{question}\n{}", said.words));
        let entry = Entry {
            said,
            basis,
            answer: true,
        };
        self.push(entry, true);
    }

    /// Each place `quote` was typed, ignoring case and how the spaces run. A
    /// whole answer may be quoted however short it is.
    pub(super) fn found(&self, quote: &str) -> Vec<Found> {
        let long = long_enough(quote);
        let quote = normalised(quote);
        if quote.is_empty() {
            return Vec::new();
        }
        let log = self.log();
        let mut found = Vec::new();
        for entry in &log.entries {
            if !(long || entry.answer && entry.said.words == quote) {
                continue;
            }
            for negated in entry.said.negated_at(&quote) {
                found.push(Found {
                    basis: entry.basis.clone(),
                    answer: entry.answer.then(|| entry.said.words.clone()),
                    negated,
                });
            }
        }
        found
    }

    /// The line the last `remember` call saved, or `None` to drop one.
    pub(crate) fn note_saved(&self, saved: Option<Added>) {
        self.log().saved = saved;
    }

    pub(crate) fn take_saved(&self) -> Option<Added> {
        self.log().saved.take()
    }

    pub(super) fn cued(&self) -> bool {
        self.log().cued
    }
}

/// The session state derives equality; the log compares by what it holds.
impl PartialEq for TypedWords {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other) || {
            let mine: Vec<Entry> = self.log().entries.iter().cloned().collect();
            mine.iter().eq(other.log().entries.iter())
        }
    }
}
