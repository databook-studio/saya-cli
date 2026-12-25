//! The engine's stop and failure lines as a client that is not a terminal is
//! told them: no command to type and no configuration key, with a code the
//! client can word for itself.

use serde_json::{Value, json};

use crate::commands::coding::TurnStop;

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

/// The sentence and the `_meta.saya.stopped` of a turn a guard paused.
pub(super) fn paused(stop: Option<TurnStop>) -> Option<(&'static str, Value)> {
    let Some(TurnStop::Paused { reason, .. }) = stop else {
        return None;
    };
    let (code, sentence) = pause_words(reason);
    Some((sentence, json!({ "reason": code })))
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
