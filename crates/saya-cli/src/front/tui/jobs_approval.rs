//! A background helper's ask, held while the operator is typing.
//!
//! The helper is not the operator's current thread of attention, so its call
//! never opens a card over a half-typed line (or over another card). It waits
//! here instead, counted on the status row ("1 approval waiting (Ctrl+J)") and
//! rung for once when it arrives. The card appears at the next moment the
//! composer is empty and no card is open, or at once through `a` on the
//! helper's row in the panel. Nothing is ever answered from here: the card is
//! the one place a call is answered.

use super::model::Model;
use super::view::jobs::{Kind, State};
use crate::chat::Question;

impl Model {
    /// How many background helper asks wait for a free moment: the status
    /// row's "N approval waiting".
    pub(crate) fn approvals_waiting(&self) -> usize {
        self.deferred.len()
    }

    /// Puts a background helper's ask: on the card when the operator is free,
    /// held otherwise. True when it took the card. Never behind another card in the ordinary queue, which
    /// would put it on the card the instant that one is answered — typing or
    /// not.
    pub(crate) fn ask_background(&mut self, question: Question) -> bool {
        if self.card.is_none() && self.composer.is_empty() {
            self.show_background_card(question);
            return true;
        }
        self.deferred.push(question);
        self.mark_waiting_rows();
        false
    }

    /// Takes the oldest held ask onto the card, when the operator is free.
    /// True when one took it.
    pub(crate) fn promote_deferred(&mut self) -> bool {
        if self.deferred.is_empty() || self.card.is_some() || !self.composer.is_empty() {
            return false;
        }
        let next = self.deferred.remove(0);
        self.show_background_card(next);
        true
    }

    /// A background helper's card opens without the keyboard, whatever the
    /// quiet window says: it opens at a moment the operator did not choose,
    /// so a key typed while no card was on screen is never an answer to it
    /// (`y`, `n`, `d`, `s` and `p` would answer). `Tab` takes the keyboard.
    fn show_background_card(&mut self, question: Question) {
        self.show_card(question);
        self.seat = super::model_card::Seat::Composer;
    }

    /// `a` on a helper's row: the card for the call `call` names, now, whatever
    /// the composer holds. False when a card is already open (that one comes
    /// first) or the call is not held here.
    pub(crate) fn open_deferred(&mut self, call: u64) -> bool {
        let Some(at) = self.deferred.iter().position(|ask| ask.id == call) else {
            return false;
        };
        if self.card.is_some() {
            return false;
        }
        let ask = self.deferred.remove(at);
        self.show_card(ask);
        true
    }

    /// Whether `call` is a held ask.
    pub(crate) fn is_deferred(&self, call: u64) -> bool {
        self.deferred.iter().any(|ask| ask.id == call)
    }

    /// States on each helper's row the call it waits on, as the held asks say.
    pub(crate) fn mark_waiting_rows(&mut self) {
        for row in &mut self.jobs.rows {
            if row.kind != Kind::Helper {
                continue;
            }
            let held = self
                .deferred
                .iter()
                .find(|ask| ask.background.as_deref() == Some(row.id.as_str()));
            if let Some(ask) = held {
                row.call = Some(ask.id);
                if row.state == State::Running {
                    row.state = State::Paused;
                }
            }
        }
    }
}
