//! What Saya says when the provider fails or a retry waits: one sentence per
//! failure with its next step, the same in the terminal and in an editor, and
//! a `reason` code a program can read. Never anything the provider sent.

use saya_agent::{ProviderFailureKind as Kind, ProviderWaitCause};

/// Each kind with its reason code and sentence.
const FAILURES: [(Kind, &str, &str); 9] = [
    (
        Kind::KeyRejected,
        "key_rejected",
        "the provider rejected the API key — check the key set for this provider",
    ),
    (
        Kind::NoCredit,
        "no_credit",
        "there is no credit left with the provider — add credit to the account or switch model",
    ),
    (
        Kind::AccessDenied,
        "access_denied",
        "the provider denied access — check that this key may use this model",
    ),
    (
        Kind::ModelUnavailable,
        "model_unavailable",
        "the model is not available from this provider — check the model name or switch model",
    ),
    (
        Kind::ContextTooLong,
        "context_too_long",
        "the conversation is too long for this model — use /compact or start a new chat",
    ),
    (
        Kind::RateLimited,
        "rate_limited",
        "the provider is still rate limiting — wait a little, then send again",
    ),
    (
        Kind::ServerError,
        "provider_error",
        "the provider had an error — try again",
    ),
    (
        Kind::RequestRejected,
        "request_rejected",
        "the provider rejected the request — check the model name and settings",
    ),
    (
        Kind::Unreachable,
        "unreachable",
        "could not reach the provider — check that it is running and the configured base_url is correct",
    ),
];

/// The sentence for `kind`.
pub(crate) fn sentence(kind: Kind) -> Option<&'static str> {
    FAILURES
        .iter()
        .find(|(known, ..)| *known == kind)
        .map(|(_, _, sentence)| *sentence)
}

/// The reason code of a failure message that is one of these sentences.
pub(crate) fn reason_of(message: &str) -> Option<&'static str> {
    let first = message.lines().next()?;
    FAILURES
        .iter()
        .find(|(_, _, sentence)| *sentence == first)
        .map(|(_, reason, _)| *reason)
}

/// `<plain reason>; trying again in <N> s (<x> of <y>)`: the one line said
/// before a retry wait. Hosts read this shape.
pub(crate) fn waiting(cause: ProviderWaitCause, seconds: u32, attempt: u8, limit: u8) -> String {
    let why = match cause {
        ProviderWaitCause::RateLimited => "the provider is rate limiting",
        ProviderWaitCause::ServerError => "the provider had an error",
        ProviderWaitCause::Network => "the connection to the provider failed",
        _ => "the reply was interrupted",
    };
    format!("{why}; trying again in {seconds} s ({attempt} of {limit})")
}

#[cfg(test)]
#[path = "provider_words_tests.rs"]
mod tests;
