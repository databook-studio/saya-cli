//! What kind of provider failure an error is, and why a retry waits. Contracts
//! only: the words a person reads are a surface's.

use serde::{Deserialize, Serialize};

use super::ProviderError;

/// What the transport says in place of a refusal's body when that body shows
/// the request no longer fits the model. The body itself is never carried.
pub(crate) const CONTEXT_TOO_LONG: &str =
    "HTTP 400: the request is longer than the model's context window";

/// The failures a person can tell apart and act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProviderFailureKind {
    KeyRejected,
    NoCredit,
    AccessDenied,
    ModelUnavailable,
    ContextTooLong,
    RateLimited,
    ServerError,
    RequestRejected,
    Unreachable,
}

/// Why the next attempt of a request is waited for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProviderWaitCause {
    RateLimited,
    ServerError,
    Network,
    /// The reply started and did not finish.
    Interrupted,
}

impl ProviderError {
    /// The kind of a refused or unanswered request, read from the transport's
    /// own message. `None` for every other failure.
    pub fn failure_kind(&self) -> Option<ProviderFailureKind> {
        use ProviderFailureKind as Kind;
        let (Self::Request(message) | Self::Unavailable(message)) = self else {
            return None;
        };
        if message == CONTEXT_TOO_LONG {
            return Some(Kind::ContextTooLong);
        }
        if let Some(status) = status_of(message) {
            return Some(match status {
                401 => Kind::KeyRejected,
                402 => Kind::NoCredit,
                403 => Kind::AccessDenied,
                404 => Kind::ModelUnavailable,
                413 => Kind::ContextTooLong,
                429 => Kind::RateLimited,
                500..=599 => Kind::ServerError,
                _ => Kind::RequestRejected,
            });
        }
        let unanswered = [
            "could not reach the provider",
            "provider request timed out while establishing",
            "the connection to the provider",
        ];
        unanswered
            .iter()
            .any(|start| message.starts_with(start))
            .then_some(Kind::Unreachable)
    }

    /// Why a retry of this failure waits.
    pub fn wait_cause(&self) -> ProviderWaitCause {
        match self.failure_kind() {
            Some(ProviderFailureKind::RateLimited) => ProviderWaitCause::RateLimited,
            Some(ProviderFailureKind::ServerError) => ProviderWaitCause::ServerError,
            Some(_) => ProviderWaitCause::Network,
            None => ProviderWaitCause::Interrupted,
        }
    }
}

/// The status a `HTTP <code>: …` message opens with.
fn status_of(message: &str) -> Option<u16> {
    message
        .strip_prefix("HTTP ")?
        .split(':')
        .next()?
        .parse()
        .ok()
}
