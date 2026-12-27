//! Signing in to a remote MCP server: OAuth 2.1 authorization code with PKCE.
//!
//! `saya mcp login <server>` discovers the server's authorization server
//! (RFC 9728 protected-resource metadata, then RFC 8414 server metadata),
//! registers a client where the server allows it (RFC 7591), sends the user's
//! browser to the authorization endpoint, catches the redirect on a loopback
//! listener, and exchanges the code. The tokens go to the OS key store
//! ([`store`]) and nowhere else; [`provider`] hands the transport a valid access
//! token and refreshes it when it ends.
//!
//! What this module refuses to do, and why:
//!
//! - **Send a credential to another origin.** The access token goes to the
//!   configured server's origin only; the refresh token goes to the token
//!   endpoint it was issued by. Discovery requests carry no configured header
//!   at all — a header holding an API key is for the server, not for whatever
//!   authorization server it names.
//! - **Follow a redirect.** Every request here is made with redirects off; a
//!   `3xx` is a refusal, so an endpoint cannot bounce a request (or its body)
//!   somewhere discovery never validated.
//! - **Trust advertised endpoints blindly.** Every endpoint is `https` (or
//!   loopback `http`), the metadata must name the issuer it was fetched for,
//!   the protected-resource document must name this server, and `S256` PKCE
//!   must be supported. Only a server on this computer may name an address on
//!   it ([`addresses`]).
//! - **Go anywhere unsaid.** Where to sign in is looked up once ([`Found`]) and
//!   used as found; hosts other than the server's own are told to the person
//!   before the browser opens.
//! - **Accept an unbound redirect.** The `state` must match exactly, an `iss`
//!   must be the issuer that was asked, the
//!   request's `Host` must be the loopback listener's own, and a mismatch ends
//!   the login rather than waiting for a better answer.
//! - **Buffer without a bound.** Every response is capped, every wait has a
//!   deadline, and the listener reads one bounded request line.
//! - **Print or keep a secret.** No token, code or verifier is printed, logged
//!   or put in an error; errors carry fixed phrases and the server's `error`
//!   code only. The authorization URL is printed — it has to be, for a host with
//!   no browser — and carries only the public challenge and `state`.

mod addresses;
mod attempt;
mod attend;
mod callback;
mod command;
mod discovery;
mod http;
mod login;
mod open;
mod pkce;
mod provider;
mod random;
mod register;
mod status;
mod store;
mod token;

#[cfg(test)]
pub(crate) mod tests;

pub(crate) use attempt::Attempt;
pub(crate) use attend::{Ended, Means, attend, find};
pub(crate) use command::{LOGIN_WAIT, Terminal, login, sign_out, signs_in};
pub(crate) use discovery::offers_sign_in;
pub(crate) use http::{client, is_loopback};
pub(crate) use login::{Found, logout, resolve_client_secret};
pub(crate) use open::{Opener, SystemOpener};
pub(crate) use provider::{SignInFlag, TokenProvider};
pub(crate) use status::{SignIn, status as sign_in_status};

/// Why a sign-in could not be used or completed. Every variant reads as one
/// sentence and carries no credential.
#[derive(Debug)]
pub(crate) enum AuthError {
    NotSignedIn(String),
    WrongResource(String),
    Expired(String),
    /// Whoever started the sign-in ended it.
    Stopped,
    /// The browser did not come back in time.
    TimedOut,
    /// The configuration no longer has the server that was signed in to.
    Changed,
    Store(String),
    Network(String),
    Protocol(String),
    /// The authorization server registers no clients and none is configured.
    NoClient,
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotSignedIn(server) => {
                write!(formatter, "not signed in: run `saya mcp login {server}`")
            }
            Self::WrongResource(server) => write!(
                formatter,
                "the stored sign-in is for a different URL: run `saya mcp login {server}`"
            ),
            Self::Expired(server) => write!(
                formatter,
                "the sign-in has expired: run `saya mcp login {server}`"
            ),
            Self::NoClient => formatter.write_str(
                "the authorization server offers no client registration, so SAYA has no client id \
                 to sign in with: set `oauth_client_id` for this server",
            ),
            Self::Changed => formatter
                .write_str("the server was removed or changed meanwhile, so nothing was saved"),
            Self::Stopped => formatter.write_str("the sign-in was cancelled"),
            Self::TimedOut => {
                formatter.write_str("timed out waiting for the browser to finish signing in")
            }
            Self::Store(reason) | Self::Network(reason) | Self::Protocol(reason) => {
                formatter.write_str(reason)
            }
        }
    }
}

impl std::error::Error for AuthError {}
