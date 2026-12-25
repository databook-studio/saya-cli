//! A turn that did not answer: how it is classified, and what a model reads
//! about it on the turns after.

use saya_store::{RedactedTurn, TurnEndKind, TurnEnding};

use crate::budget_wording::budget_partial_message;
use crate::chat::ChatOutcome;

/// A turn that ended without an answer: what the agent had written, and how it
/// ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unfinished {
    pub(crate) answer: String,
    pub(crate) ending: TurnEnding,
}

/// The ending of an outcome, or `None` for an answered turn.
pub(crate) fn of_outcome(outcome: &ChatOutcome) -> Option<TurnEnding> {
    Some(match outcome {
        ChatOutcome::Answered => return None,
        ChatOutcome::Cancelled => TurnEnding::new(TurnEndKind::Cancelled, ""),
        ChatOutcome::Paused { message, guard } => {
            let mut ending = TurnEnding::new(TurnEndKind::Paused, message);
            ending.guard = Some((*guard).to_owned());
            ending
        }
        ChatOutcome::Stopped(budget) => TurnEnding::new(
            TurnEndKind::Limit,
            &budget_partial_message(budget.dimension),
        ),
        ChatOutcome::Failed { message } => TurnEnding::new(TurnEndKind::Failed, message),
    })
}

/// How the ending reads, without naming the files.
pub(crate) fn how_words(ending: &TurnEnding) -> String {
    let lead = match ending.how {
        TurnEndKind::Cancelled => "the user stopped it",
        TurnEndKind::Paused => "it was paused",
        TurnEndKind::Limit => "it reached a limit",
        TurnEndKind::Failed => "it failed",
    };
    if ending.reason.is_empty() {
        lead.to_owned()
    } else {
        format!("{lead}: {}", ending.reason.trim_end_matches('.'))
    }
}

/// The engine's note that follows the partial answer in a model's history.
pub(crate) fn note(ending: &TurnEnding) -> String {
    let mut note = format!(
        "[Saya: this request was not finished; {}.",
        how_words(ending)
    );
    if !ending.files.is_empty() {
        note.push_str(&format!(" Files it changed: {}", ending.files.join(", ")));
        if ending.more_files > 0 {
            note.push_str(&format!(" and {} more", ending.more_files));
        }
        note.push('.');
    }
    note.push_str(" Do not say it was completed, and do not start it again unless asked.]");
    note
}

/// The assistant message a history holds for `answer` under `ending`: never
/// empty, so no request carries two user messages in a row.
pub(crate) fn replayed(answer: &str, ending: Option<&TurnEnding>) -> String {
    let Some(ending) = ending else {
        return answer.to_owned();
    };
    match answer.trim_end() {
        "" => note(ending),
        written => format!("{written}\n\n{}", note(ending)),
    }
}

/// [`replayed`] for a recorded turn.
pub(crate) fn replayed_turn(turn: &RedactedTurn) -> String {
    replayed(&turn.assistant, turn.ended.as_ref())
}

#[cfg(test)]
#[path = "turn_ending_tests.rs"]
mod tests;
