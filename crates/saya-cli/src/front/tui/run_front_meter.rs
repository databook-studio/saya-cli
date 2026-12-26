//! A settled turn's meters: the share of the model's window its last request
//! used, and what the session has cost so far — as the queue's one message, so
//! the row is a pure function of what the run reported.
//!
//! The turn folds into the session's books here, at the same settlement that
//! takes its record: the spend is a session total, and the last request is the
//! one the window is measured against. Neither figure is inferred. An unknown
//! window, or no reported cost, is absent, and the row says nothing about it.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::run_front::Forward;
use super::view::Meters;
use crate::chat::ChatOutcome;
use crate::front::line::TurnRecord;
use crate::interactive::session::state::SessionState;

impl Forward {
    /// Hands the front the session's books and the window its model is known
    /// to have: what a settled turn folds into, and what the meter divides by.
    pub(crate) fn watch(&self, state: Arc<Mutex<SessionState>>, window: Option<u64>) {
        *self.book() = Some(state);
        self.set_window(window);
    }

    /// States the window of the model now in force: a `/model` that changed it
    /// changes what the meter divides by, without touching the spend.
    pub(crate) fn set_window(&self, window: Option<u64>) {
        *self.window.lock().unwrap_or_else(PoisonError::into_inner) = window;
    }

    /// States the prices and the `[ui] status_cost` switch in force:
    /// what turns the session's usage into the row's cost, and whether the
    /// segment shows at all.
    pub(crate) fn set_cost_policy(&self, prices: saya_config::PriceBook, show: bool) {
        *self.prices.lock().unwrap_or_else(PoisonError::into_inner) = (prices, show);
    }

    /// The prices and switch last stated.
    fn cost_policy(&self) -> (saya_config::PriceBook, bool) {
        self.prices
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The session's books, when the launch handed them over.
    pub(super) fn book(&self) -> MutexGuard<'_, Option<Arc<Mutex<SessionState>>>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The row's meters for a session's books. The token total and the cost come
/// from the same usage `/usage` reads — the estimate is the panel's own
/// [`crate::interactive::usage::SessionUsage::estimated_cost`] — so the two can
/// never state different figures. `show` is `[ui] status_cost`: off, nothing.
pub(super) fn meters_of(
    state: &SessionState,
    window: Option<u64>,
    prices: &saya_config::PriceBook,
    show: bool,
) -> Meters {
    if !show {
        return Meters::default();
    }
    Meters {
        input_tokens: state.usage.last_input_tokens(),
        window_tokens: window,
        cost_micros: state.usage.cost_micros(),
        session_tokens: state.usage.total_tokens(),
        estimated_micros: state
            .usage
            .estimated_cost(prices)
            .map(|estimate| estimate.micros),
    }
}

/// Folds the turn into the session's books and hands the row its meters.
pub(super) fn note(front: &Forward, outcome: &ChatOutcome, record: &TurnRecord) {
    let books = front.book().clone();
    let window = *front
        .window
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (prices, show) = front.cost_policy();
    let meters = match books {
        Some(books) => {
            let mut guard = books
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let state = &mut *guard;
            record
                .totals
                .fold_into(&mut state.usage, &state.model, outcome);
            let sent = record.totals.latest.map(|usage| usage.input_tokens);
            state.usage.note_request(sent, record.totals.cost_micros);
            meters_of(state, window, &prices, show)
        }
        // No books were handed over — a front built without a session — so the
        // turn's own report is all there is to state.
        None if show => Meters {
            input_tokens: record.totals.latest.map(|usage| usage.input_tokens),
            window_tokens: window,
            cost_micros: record.totals.cost_micros,
            ..Meters::default()
        },
        None => Meters::default(),
    };
    if meters != Meters::default() {
        let _ = front.msgs.send(super::msg::Msg::Meters(meters));
    }
}

#[cfg(test)]
#[path = "run_front_meter_tests.rs"]
mod tests;
