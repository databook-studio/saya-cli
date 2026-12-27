//! How one turn of an open run ended, as an attended surface would show it.
//!
//! A turn can stop on its own question budget, on a progress guard, or on any
//! other failure, and the three read differently: the first is chat's partial
//! wording, the second is a pause the operator continues with another message,
//! the third is a failure. The reading is keyed on the failure CLASS — never on
//! "the turn stopped" — because a backstop is a failure, not a pause.

use saya_agent::{BudgetDimension, ProviderFailureKind};
use saya_types::{CodingFailureClass, CodingRunFailure};

use crate::budget_wording::budget_partial_message;

/// The sentence Saya says for a failure class, when it has one of its own: the
/// one table a run's failure is read through, so a surface says what Saya knows
/// about the class and never anything the provider sent. A job keeps a class,
/// never a provider's text, which is why the class is what this table is keyed
/// on.
fn sentence(class: CodingFailureClass) -> Option<String> {
    match class {
        // The wording the one-shot `ask` has always used for a provider it
        // could not reach, followed by the one next step that helps: the
        // endpoint, never a fresh `config init`.
        CodingFailureClass::ProviderError => Some(format!(
            "{}\n{}",
            crate::provider_words::sentence(ProviderFailureKind::Unreachable)?,
            crate::agent::provider::PROVIDER_UNREACHABLE_ADVICE
        )),
        _ => None,
    }
}

/// The limit a pause names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PausedAt {
    /// The dotted configuration key.
    pub(crate) key: String,
    pub(crate) value: Option<u64>,
    pub(crate) measured: Option<u64>,
}

impl PausedAt {
    /// The limit `failure` names, when it names one.
    pub(crate) fn of(failure: &CodingRunFailure) -> Option<Self> {
        failure.limit.as_deref().map(|key| Self {
            key: key.to_owned(),
            value: failure.limit_value,
            measured: failure.measured,
        })
    }

    /// The same, from a saved ending.
    pub(crate) fn of_ending(ending: &saya_store::TurnEnding) -> Option<Self> {
        ending.limit.as_ref().map(|limit| Self {
            key: limit.key.clone(),
            value: Some(limit.value),
            measured: Some(limit.measured),
        })
    }

    /// As a record keeps it: only with both figures.
    pub(crate) fn kept(&self) -> Option<saya_store::EndingLimit> {
        Some(saya_store::EndingLimit {
            key: self.key.clone(),
            value: self.value?,
            measured: self.measured?,
        })
    }
}

/// What ended one turn, and the one line that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TurnStop {
    /// The turn's own question budget stopped it before it answered in full:
    /// chat's partial wording, and the run keeps taking turns.
    Budget {
        dimension: BudgetDimension,
        message: String,
    },
    /// A progress guard stopped the turn. It is a pause, and the message is the
    /// guard's own, naming the key to raise.
    Paused {
        message: String,
        /// The guard's class, for a surface that words the pause itself.
        reason: &'static str,
        /// The limit it names and what was measured against it, when it does.
        limit: Option<PausedAt>,
    },
    /// Anything else stopped the turn: a failure, with its own message.
    Failed { message: String },
}

impl TurnStop {
    /// The reading of a turn that stopped on its own question budget.
    pub(crate) fn budget(dimension: BudgetDimension) -> Self {
        Self::Budget {
            dimension,
            message: budget_partial_message(dimension),
        }
    }

    /// The reading of a turn whose latched stop is `failure`.
    ///
    /// A guard class is a pause with the guard's message; every other class —
    /// a backstop included — is a failure, because a backstop is a runaway
    /// bound the operator raised, never an invitation to continue.
    pub(crate) fn of_failure(failure: &CodingRunFailure) -> Self {
        let message = match (failure.message.as_deref(), sentence(failure.class)) {
            (Some(message), _) => message.to_owned(),
            // The class Saya has a sentence for says it: the run kept a class
            // and no text of its own, so this is the whole of what it knows.
            (None, Some(sentence)) => sentence,
            (None, None) => format!("stopped: the run failed ({})", failure.class.as_str()),
        };
        if super::failure::is_guard(failure.class) {
            Self::Paused {
                message,
                reason: failure.class.as_str(),
                limit: PausedAt::of(failure),
            }
        } else {
            Self::Failed { message }
        }
    }

    /// Whether this stop is a pause a further message continues.
    #[allow(dead_code)] // no production reader yet: only `turn_stop_tests` asks this
    pub(crate) const fn paused(&self) -> bool {
        matches!(self, Self::Paused { .. })
    }

    /// The one line that says what ended the turn.
    #[allow(dead_code)] // no production reader yet: only `turn_stop_tests` prints it
    pub(crate) fn message(&self) -> &str {
        match self {
            Self::Budget { message, .. }
            | Self::Paused { message, .. }
            | Self::Failed { message } => message,
        }
    }

    /// The dimension the question budget stopped on, when that is what stopped
    /// the turn.
    #[allow(dead_code)] // no production reader yet: only `turn_stop_tests` reads it
    pub(crate) const fn dimension(&self) -> Option<BudgetDimension> {
        match self {
            Self::Budget { dimension, .. } => Some(*dimension),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "turn_stop_tests.rs"]
mod tests;
