//! The session's transcript: the turns that settled, and the saved record they
//! ride.
//!
//! A session outlives the run behind it, so what it remembers of the
//! conversation is what it saves: one turn per message, oldest first, and every
//! other field of the record the last save wrote. A turn that stopped, paused,
//! failed or was cancelled keeps what the agent had written and how it ended
//! — the same rule the run's own history follows, so a resumed epoch is seeded
//! with the requests that were made.

use saya_store::{RedactedSession, RedactedTurn, TurnEnding};

use super::ChatOutcome;
use crate::interactive::session::continuation::compaction::manual::COMPACT_KEEP_TAIL_TURNS;

/// One settled turn: what the operator asked, and the answer a history holds
/// for it — the note of how it ended included, when it did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SettledTurn {
    /// The operator's own words.
    pub(crate) prompt: String,
    /// The answer the turn settled on.
    pub(crate) answer: String,
    /// The turn read database data.
    pub(crate) data_derived: bool,
}

/// A session's saved record, read as its transcript.
pub(crate) struct Transcript {
    record: RedactedSession,
    /// How many of the record's oldest turns the last compaction folded into
    /// the summary: the pairs a run no longer replays. Kept in memory, because
    /// the record states the summary and never the fold — a record loaded from
    /// disk is a conversation whose fold this session did not perform.
    folded: usize,
}

impl Transcript {
    /// The transcript of a saved record: every pair it holds, and everything
    /// else the record carries — a field this session does not touch is a
    /// field the next save must write unchanged, so a record loaded with no
    /// run link saves back byte for byte.
    pub(crate) fn from_record(record: RedactedSession) -> Self {
        Self { record, folded: 0 }
    }

    /// The record as it was loaded, and as the next save writes it.
    pub(crate) fn record(&self) -> &RedactedSession {
        &self.record
    }

    /// The record as the next save writes it.
    pub(crate) fn into_record(self) -> RedactedSession {
        self.record
    }

    /// The record, for the one field the session states itself after a run is
    /// prepared: the run link a rollover replaces.
    pub(crate) fn record_mut(&mut self) -> &mut RedactedSession {
        &mut self.record
    }

    /// Forgets the conversation: `/clear` starts the next run with nothing, so
    /// neither the seed nor the saved turns carry a word of it — and no summary
    /// of it either, since a summary of a cleared conversation is a memory the
    /// operator asked to forget.
    pub(crate) fn clear(&mut self) {
        self.record.turns.clear();
        self.record.title = None;
        self.record.compaction_summary = None;
        self.folded = 0;
    }

    /// Forgets the last settled turn: the edited message replaces it, so the
    /// conversation the next run is composed from no longer carries it. The
    /// compaction fold is clamped with it, exactly as a shorter record leaves it.
    pub(crate) fn forget_last(&mut self) -> Option<RedactedTurn> {
        let forgotten = self.record.turns.pop();
        self.folded = self.folded.min(self.record.turns.len());
        forgotten
    }

    /// Saves the narrative a compaction folded the older turns into: it is the
    /// working memory the run after the rollover replays, ahead of the pairs the
    /// compaction kept verbatim. The turns themselves stay — what was said does
    /// not change when working memory shrinks.
    pub(crate) fn save_summary(&mut self, summary: &str) {
        let summary = summary.trim();
        self.record.compaction_summary = (!summary.is_empty()).then(|| summary.to_owned());
        // The fold is the plan's own: every turn but the tail it keeps
        // verbatim, so the pairs before the tail are the ones a run stops
        // replaying.
        self.folded = self
            .record
            .turns
            .len()
            .saturating_sub(COMPACT_KEEP_TAIL_TURNS);
    }

    /// The working memory a run replays, as the compaction plans against it:
    /// the summary a compaction saved, ahead of the pairs it kept verbatim —
    /// the same shape [`super::Rollover`] seeds the run that follows with. A
    /// summariser that read the folded turns again would re-pin facts the
    /// session has already forgotten, which is exactly what a compaction must
    /// never do.
    pub(crate) fn replayed(&self, data_allowed: bool) -> Vec<saya_agent::ChatMessage> {
        let may_send = |derived| crate::data_replay::may_send(derived, data_allowed);
        let mut history = Vec::new();
        if let Some(summary) = &self.record.compaction_summary
            && may_send(self.summary_data_derived())
        {
            history.push(saya_agent::ChatMessage::text("user", summary.clone()));
            history.push(saya_agent::ChatMessage::text(
                "assistant",
                super::rollover::SUMMARY_ACK,
            ));
        }
        let kept = self.turns().into_iter().skip(self.folded);
        for turn in kept.filter(|turn| may_send(turn.data_derived)) {
            history.push(saya_agent::ChatMessage::text("user", turn.prompt));
            history.push(saya_agent::ChatMessage::text("assistant", turn.answer));
        }
        history
    }

    /// Whether the saved summary may hold database data: any turn it was made
    /// from did, or it came with no turns to check.
    pub(crate) fn summary_data_derived(&self) -> bool {
        let turns = &self.record.turns;
        turns.is_empty() || turns.iter().any(|turn| turn.database_derived)
    }

    /// The answer of the newest turn that answered.
    pub(crate) fn last_answer(&self) -> Option<String> {
        let answered = |turn: &&RedactedTurn| turn.ended.is_none();
        let turn = self.record.turns.iter().rev().find(answered)?;
        Some(turn.assistant.clone())
    }

    /// The settled turns, oldest first: what a new epoch is seeded with.
    pub(crate) fn turns(&self) -> Vec<SettledTurn> {
        self.record
            .turns
            .iter()
            .map(|turn| SettledTurn {
                prompt: turn.user.clone(),
                answer: crate::turn_ending::replayed_turn(turn),
                data_derived: turn.database_derived,
            })
            .collect()
    }

    /// Keeps the messages steered into the turn just settled on that turn, where
    /// the saved record and the export read them. A turn with none is left as
    /// it is.
    pub(crate) fn attach_steers(&mut self, steers: Vec<saya_store::RedactedSteer>) {
        if steers.is_empty() {
            return;
        }
        if let Some(turn) = self.record.turns.last_mut() {
            turn.steers = steers;
        }
    }

    /// Records one turn, and reports whether it answered (only an answered
    /// turn is compacted on). Any other keeps what the agent had written and
    /// how it ended.
    pub(crate) fn settle(
        &mut self,
        prompt: &str,
        answer: &str,
        outcome: &ChatOutcome,
        data_derived: bool,
    ) -> bool {
        let ended = crate::turn_ending::of_outcome(outcome);
        let answered = ended.is_none();
        self.record.turns.push(RedactedTurn {
            user: prompt.to_owned(),
            assistant: answer.to_owned(),
            database_derived: data_derived,
            ended,
            ..Default::default()
        });
        answered
    }

    /// States the run's own account of how the newest turn ended, which also
    /// names the files it changed.
    pub(crate) fn describe_last(&mut self, ending: TurnEnding) {
        if let Some(turn) = self.record.turns.last_mut()
            && turn.ended.is_some()
        {
            turn.ended = Some(ending);
        }
    }
}

#[cfg(test)]
#[path = "transcript_tests.rs"]
mod tests;
