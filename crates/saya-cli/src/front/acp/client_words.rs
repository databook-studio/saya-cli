//! The engine's stop and failure lines as a client that is not a terminal is
//! told them: no command to type and no configuration key, with a code the
//! client can word for itself.

use serde_json::{Value, json};

use crate::commands::coding::{CostStop, PausedAt, TurnStop};

/// What a part of a line names that only a terminal user can act on.
const TERMINAL: [&str; 3] = ["`saya ", "limits.", "`/"];

/// `text` without the parts that name a command or a configuration key. A line
/// that was nothing else says that a limit stopped it.
pub(super) fn without_commands(text: &str) -> String {
    let kept: Vec<&str> = (text.split("; "))
        .filter(|part| !TERMINAL.iter().any(|named| part.contains(named)))
        .collect();
    match kept.is_empty() {
        true => "stopped at a limit".to_owned(),
        false => kept.join("; "),
    }
}

/// The sentence and the `_meta.saya.stopped` of a turn a guard paused. A
/// spending limit is named, with what was spent.
pub(super) fn paused(stop: Option<TurnStop>) -> Option<(String, Value)> {
    let Some(TurnStop::Paused { reason, limit, .. }) = stop else {
        return None;
    };
    Some(paused_at(reason, limit.as_ref()))
}

/// The same for a guard and the limit it named, read from a turn's stop or from
/// a saved one.
pub(super) fn paused_at(guard: &str, limit: Option<&PausedAt>) -> (String, Value) {
    let (code, sentence) = pause_words(guard);
    let mut why = json!({ "reason": code });
    match limit.and_then(super::spending::paused) {
        Some((named, spending)) => {
            why["spending"] = spending;
            (named, why)
        }
        None => {
            let unread = limit.and_then(super::spending::paused_unread);
            (unread.unwrap_or(sentence).to_owned(), why)
        }
    }
}

/// Why a helper stopped, in the same words as a paused prompt's `stopped`.
pub(super) fn cost_stop(stop: &CostStop) -> Value {
    paused_at("cost", stop.0.as_ref()).1
}

/// The client's code and sentence for the guard of class `guard`.
pub(super) fn pause_words(guard: &str) -> (&'static str, &'static str) {
    match guard {
        "no_progress" => (
            "noProgress",
            "Stopped: the last steps made no progress. Send a message to carry on.",
        ),
        "repeating" => (
            "repeating",
            "Stopped: one call kept giving the same result. Send a message to carry on.",
        ),
        "wall_clock" => (
            "wallClock",
            "Stopped: the time limit was reached. Send a message to carry on.",
        ),
        "cost" => ("cost", "Stopped: the cost limit was reached."),
        _ => ("limit", "Stopped at a limit. Send a message to carry on."),
    }
}
