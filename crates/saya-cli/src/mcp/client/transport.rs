//! What the client needs from the way it reaches one server.
//!
//! A server is a child process spoken to over pipes ([`super::process`]) or a
//! remote endpoint spoken to over HTTP ([`super::remote`]). Everything above
//! this seam — the handshake, the bounded listing, the call's redaction — is
//! the same for both, so one server cannot be held to weaker bounds because of
//! how it is reached.
//!
//! Every method is blocking and bounded by the timeout it is given: a surface
//! composes a server from synchronous code, and the same handle serves an async
//! call later through `spawn_blocking`.

use std::time::Duration;

use super::bounds::PROTOCOL_VERSION;

/// What a server that writes something else where its messages go is told.
pub(super) const NOT_PROTOCOL: &str = "the server wrote something that is not a protocol message \
     where its messages go (a server's logs belong on stderr)";

/// A time as a person reads it.
pub(crate) fn said_time(time: Duration) -> String {
    let millis = time.as_millis();
    if millis >= 1000 && millis.is_multiple_of(1000) {
        format!("{} s", millis / 1000)
    } else {
        format!("{millis} ms")
    }
}

/// What every transport says of a server that ran out of `time`.
pub(super) fn out_of_time(time: Duration) -> String {
    format!("the server did not answer within {}", said_time(time))
}

pub(crate) trait Transport: Send + Sync {
    /// Sends one request frame and returns the reply whose id is `id`, as the
    /// bytes of one JSON object. Every failure is a sentence for the report;
    /// none repeats a credential.
    fn exchange(&self, frame: &[u8], id: u64, timeout: Duration) -> Result<Vec<u8>, String>;

    /// Sends one notification, which has no reply to wait for.
    fn notify(&self, frame: &[u8], timeout: Duration) -> Result<(), String>;

    /// The tail of what the server said on its own diagnostic channel, for a
    /// report. Empty where it has none.
    fn diagnostics(&self) -> String {
        String::new()
    }

    /// Credential values this transport holds *now* beyond the ones the client
    /// was handed at connect: a refreshed access token, for instance. Scrubbed
    /// from what a server echoes back.
    fn live_secrets(&self) -> Vec<String> {
        Vec::new()
    }

    /// The protocol revision this transport asks for in `initialize`.
    fn protocol_version(&self) -> &'static str {
        PROTOCOL_VERSION
    }

    /// The revision the server answered with, once it has.
    fn negotiated(&self, _version: &str) {}
}
