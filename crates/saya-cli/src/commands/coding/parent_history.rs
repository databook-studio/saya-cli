//! The turns a run has completed, and the history its next turn replays.
//!
//! Chat builds a turn's history from the (user prompt, assistant answer)
//! pairs of the turns before it — tool arguments and results are never
//! replayed, only the prompt and the final answer text
//! (`.../interactive/session/state/recording.rs`, `provider_request_history`)
//! — and leaves the bounding to the one shared assembly every run goes
//! through: `saya_agent::build_messages`, called by the agent loop against
//! `AgentLimits::context_byte_budget`. This module keeps the same list for an
//! open job run, so a further turn carries the same shape of history as the
//! next chat message and is bounded by the same function, against the same
//! budget: the newest pairs kept, the oldest dropped from the front.

use crate::chat::SettledTurn;
use saya_agent::ChatMessage;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The conversation a run carries, oldest first: the pairs it was seeded with
/// when it opened, then the turns it has completed.
///
/// Append-only in its completed turns, so a later turn's history begins with
/// exactly the history the turn before it carried whenever the bound dropped
/// nothing — the provider's prompt cache then keeps what it already has.
pub(in crate::commands::coding::parent) struct TurnHistory {
    /// The conversation the run was seeded with when it opened, in the order it
    /// arrived: a session replays the transcript of the run before it into the
    /// run it prepares. It stays at the front of every turn's history, so the
    /// first turn already carries the conversation it continues.
    seed: Vec<SettledTurn>,
    turns: Mutex<Vec<SettledTurn>>,
    /// Whether the run's own endpoint may receive query data.
    data_allowed: bool,
}

impl TurnHistory {
    /// The history a run opens with: the seeded pairs, oldest first, ahead of a
    /// list of completed turns that starts empty.
    ///
    /// An empty seed is the run that begins with no conversation, which is
    /// every job surface today — its first turn sends exactly the bytes it
    /// always did.
    pub(in crate::commands::coding::parent) fn seeded(
        seed: Vec<SettledTurn>,
        data_allowed: bool,
        hold: &crate::data_hold::DataHold,
    ) -> Self {
        if data_allowed && seed.iter().any(|turn| turn.data_derived) {
            hold.hold();
        }
        Self {
            seed,
            data_allowed,
            turns: Mutex::new(Vec::new()),
        }
    }

    /// Records a turn with the answer it settled on. A turn that did not
    /// answer is recorded too, its answer carrying the note of how it ended
    /// (`crate::turn_ending`), as chat's saved record replays it.
    pub(in crate::commands::coding::parent) fn record(
        &self,
        prompt: &str,
        answer: &str,
        data_derived: bool,
    ) {
        self.lock().push(SettledTurn {
            prompt: prompt.to_owned(),
            answer: answer.to_owned(),
            data_derived,
        });
    }

    /// The history the turn about to run replays: one (user, assistant) pair
    /// per seeded and completed turn, oldest first, in chat's own shape. Empty
    /// for a run seeded with nothing, before its first turn, so that turn's
    /// request is unchanged.
    ///
    /// Unbounded here on purpose — the shared assembly trims it to the run's
    /// context byte budget exactly as it trims chat's, so a job can never
    /// bound history by a rule of its own.
    pub(in crate::commands::coding::parent) fn replay(&self) -> Vec<ChatMessage> {
        self.seed
            .iter()
            .chain(self.lock().iter())
            // A turn that read database data stays here where this run's
            // endpoint may not receive it.
            .filter(|turn| crate::data_replay::may_send(turn.data_derived, self.data_allowed))
            .flat_map(|turn: &SettledTurn| {
                [
                    ChatMessage::text("user", turn.prompt.clone()),
                    ChatMessage::text("assistant", turn.answer.clone()),
                ]
            })
            .collect()
    }

    fn lock(&self) -> MutexGuard<'_, Vec<SettledTurn>> {
        self.turns.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::{SettledTurn, TurnHistory};

    #[test]
    fn a_data_turn_is_not_replayed_to_an_endpoint_that_may_not_have_it() {
        let turn = |prompt: &str, data_derived| SettledTurn {
            prompt: prompt.into(),
            answer: format!("about {prompt}"),
            data_derived,
        };
        let words = |allowed| {
            let history = TurnHistory::seeded(
                vec![turn("seeded-data", true)],
                allowed,
                &Default::default(),
            );
            history.record("run-data", "about run-data", true);
            history.record("plain", "about plain", false);
            serde_json::to_string(&history.replay()).unwrap()
        };
        let withheld = words(false);
        assert!(!withheld.contains("-data"), "{withheld}");
        assert!(withheld.contains("about plain"), "{withheld}");
        let kept = words(true);
        assert!(kept.contains("seeded-data") && kept.contains("run-data"));
    }
}
