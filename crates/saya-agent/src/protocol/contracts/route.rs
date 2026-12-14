//! The route a turn takes when the endpoint serving it changes mid-run.

use serde::{Deserialize, Serialize};

/// Why a run moved to another endpoint.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RouteReason {
    /// The serving endpoint stayed unavailable after its retries.
    Fallback,
    /// The run was stuck and moved to the stronger endpoint.
    Escalate,
    /// A review turn started on the review endpoint.
    Review,
}

impl RouteReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fallback => "fallback",
            Self::Escalate => "escalate",
            Self::Review => "review",
        }
    }
}

/// The endpoint a run is now served by. Content-free: names only, never a key
/// or a URL.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RouteChange {
    pub reason: RouteReason,
    /// The configured endpoint name, when the target is a named endpoint.
    pub label: Option<String>,
    pub provider: String,
    pub model: String,
}

/// What stopped a run in its tracks, for the escalation decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EscalationTrigger {
    /// The progress classifier's non-progress verdict (no progress, or the same
    /// result repeating).
    NoProgress,
    /// The same call failed this many times in a row.
    RepeatedFailure,
}

impl EscalationTrigger {
    /// One line saying why escalation is offered.
    pub fn reason(self) -> &'static str {
        match self {
            Self::NoProgress => "the task has stopped making progress",
            Self::RepeatedFailure => "the same step failed several times in a row",
        }
    }
}
