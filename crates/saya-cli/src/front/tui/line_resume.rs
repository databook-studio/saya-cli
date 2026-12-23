//! `/resume` on the surface's own line: the record opened in place of the
//! session the surface is on.
//!
//! The line the surface drives is one thread's, and every operation it states
//! waits for the one before it (`super::line_surface`), so a resume typed while
//! a turn runs waits for that turn rather than swapping the run under it — the
//! line front's own rule, kept for free.
//!
//! The record itself is [`crate::interactive::session::lifecycle::resume_mid`]'s:
//! the current session saved first, the record loaded through the store's own
//! resume path, its folder checked, and the refusal in one sentence. What this
//! file adds is what only the surface can do — the run it is on is given up, the
//! record is opened by the one opener a launch uses (`Line::resumed`), the
//! launch's state cell moves with it, and the frame says what happened.

use std::sync::{Arc, Mutex, PoisonError};

use super::invocables::Invocables;
use super::msg::ResumedView;
use super::run_front::Forward;
use crate::interactive::session::lifecycle::resume_mid::{self, MidResume, ResumeMid};
use crate::interactive::session::line_chat::Line;

/// How many of a resumed record's turns the transcript shows: enough to read
/// what the conversation was, few enough that an old session does not bury the
/// one the operator just came back to.
pub(crate) const RESUMED_TAIL: usize = 4;

/// What a resume asks the line's thread for: the record's id, the store it is
/// saved in, the session's own state — saved first, replaced when the record
/// opens — and where the run's job records live, which is where a folder's lease
/// is looked for.
pub(crate) struct ResumeAsk {
    pub(crate) id: String,
    pub(crate) store: saya_store::FsSessionStore,
    pub(crate) state: Arc<Mutex<crate::interactive::SessionState>>,
    pub(crate) state_root: std::path::PathBuf,
}

/// The line the surface drives from here on, and the one sentence it says about
/// it — or the refusal, on the line it was on.
pub(crate) async fn resume(line: Line, front: &Forward, ask: ResumeAsk) -> Line {
    let current = ask
        .state
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let loaded = resume_mid::resume_mid_session(ResumeMid {
        store: &ask.store,
        current: &current,
        id: &ask.id,
        state_root: &ask.state_root,
    })
    .await;
    let loaded = match loaded {
        MidResume::Loaded(loaded) => loaded,
        MidResume::Refused(sentence) => {
            front.say(sentence);
            return line;
        }
    };
    let record = resume_mid::record_of(&loaded);
    let notice = resume_mid::resumed_notice(&record);
    let turns = tail(&record);
    let model = loaded.model.clone();
    let database = loaded.profile.clone();
    let commands = current.user_commands.clone();
    let (line, opened) = line.resumed(&loaded).await;
    match opened {
        Ok(said) => {
            // The session the surface is on is the record's from here on: the
            // launch's own state cell moves with it, so the next save writes the
            // resumed session and the row reads the facts it states.
            *ask.state.lock().unwrap_or_else(PoisonError::into_inner) = *loaded;
            if let Some(said) = said {
                front.note(said);
            }
            let invocables = Invocables::of(&commands, line.skills());
            front.resumed(ResumedView {
                invocables,
                notice,
                turns,
                model,
                database,
            });
            line
        }
        Err(sentence) => {
            front.say(sentence);
            line
        }
    }
}

/// The turns the transcript shows for a resumed record: its last few, oldest
/// first, so the operator reads the conversation they came back to without the
/// pane filling with an old one.
fn tail(record: &saya_store::RedactedSession) -> Vec<(String, String)> {
    let turns = &record.turns;
    let from = turns.len().saturating_sub(RESUMED_TAIL);
    turns[from..]
        .iter()
        .map(|turn| (turn.user.clone(), shown_answer(turn)))
        .collect()
}

/// The turn's answer as the transcript shows it: a steer sits between the text
/// before it and the text after it, as the `↳ steered:` line the turn showed
/// live.
fn shown_answer(turn: &saya_store::RedactedTurn) -> String {
    let mut out = String::new();
    let mut from = 0;
    for steer in &turn.steers {
        let mut at = steer.after.min(turn.assistant.len()).max(from);
        while !turn.assistant.is_char_boundary(at) {
            at -= 1;
        }
        out.push_str(turn.assistant[from..at].trim());
        out.push_str(&format!("\n\n↳ steered: {}\n\n", steer.text.trim()));
        from = at;
    }
    out.push_str(turn.assistant[from..].trim());
    let mut shown = if turn.steers.is_empty() {
        turn.assistant.clone()
    } else {
        out.trim().to_owned()
    };
    if let Some(ended) = &turn.ended {
        if !shown.trim().is_empty() {
            shown.push_str("\n\n");
        }
        shown.push_str(&format!(
            "↳ not finished: {}",
            crate::turn_ending::how_words(ended)
        ));
    }
    shown
}

#[cfg(test)]
mod tests {
    use saya_store::{RedactedSteer, RedactedTurn};

    #[test]
    fn a_resumed_turn_shows_its_steer_between_the_two_answers() {
        let turn = RedactedTurn {
            user: "q".into(),
            assistant: "It passes.\n\nIl passe.".into(),
            steers: vec![RedactedSteer {
                text: "Also answer in French.".into(),
                after: "It passes.".len(),
            }],
            ..Default::default()
        };
        assert_eq!(
            super::shown_answer(&turn),
            "It passes.\n\n↳ steered: Also answer in French.\n\nIl passe."
        );
    }

    #[test]
    fn a_resumed_stopped_turn_says_it_was_not_finished() {
        let turn = RedactedTurn {
            assistant: "half".into(),
            ended: Some(saya_store::TurnEnding::new(
                saya_store::TurnEndKind::Cancelled,
                "",
            )),
            ..Default::default()
        };
        assert_eq!(
            super::shown_answer(&turn),
            "half\n\n↳ not finished: the user stopped it"
        );
    }

    #[test]
    fn a_resumed_turn_without_steers_shows_its_answer_unchanged() {
        let turn = RedactedTurn {
            assistant: "  one\n\ntwo ".into(),
            ..Default::default()
        };
        assert_eq!(super::shown_answer(&turn), "  one\n\ntwo ");
    }
}
