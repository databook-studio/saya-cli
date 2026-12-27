//! Managing the configured MCP servers, for every surface: what a change may
//! say, what a server is as shown before anything starts, and which server a
//! test names. Typed in and typed out: an adapter parses its own input, words
//! what only it can word, and prints or sends the result.

mod change;
mod save;
mod signing;
mod view;

pub(crate) use change::{Given, KeySource, Wanted, WantedReach, permitted, validated};
pub(crate) use save::{planned_change, save};
pub(crate) use signing::{Forgotten, forget, leaving_sign_in, still_has, to_sign_in, to_sign_out};
pub(crate) use view::{
    Listed, Listing, Unknown, chosen_for_test, layer_of, list, resolver, statements,
};

use std::time::Duration;

/// Why a request is not carried out. `Invalid` is a request that could never be
/// accepted; `Refused` is one this configuration or person does not allow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    Invalid(String),
    Refused(String),
    /// A key not stored for this server, not marked as the person's choice:
    /// each surface says in its own words how it is chosen.
    KeyNotOwn {
        server: String,
        name: String,
    },
}

fn invalid(message: impl Into<String>) -> Refusal {
    Refusal::Invalid(message.into())
}

/// How long one test of a server may take.
pub(crate) const TEST_LIMIT: Duration = Duration::from_secs(crate::mcp::client::TEST_SECONDS);

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
