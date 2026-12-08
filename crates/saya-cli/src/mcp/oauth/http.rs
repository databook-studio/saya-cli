//! The bounded HTTP every sign-in request goes through.
//!
//! One client, one rule set: no redirects, a hard timeout, and no header the
//! operator configured for the MCP server. A response is read in chunks against
//! a byte cap, so an endpoint that streams forever costs the cap and no more.

use std::time::Duration;

use reqwest::header::{HeaderMap, WWW_AUTHENTICATE};
use reqwest::{Client, RequestBuilder, StatusCode, redirect};

use super::AuthError;

/// What one metadata, registration or token response may weigh.
pub(super) const MAX_BODY_BYTES: usize = 64 * 1024;

/// One request's whole life, connect to last byte.
pub(super) const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// The client for sign-in traffic. `loopback` turns the environment's proxy off:
/// a development server on this machine must not be sent through a proxy that
/// cannot reach it (or that could read it).
pub(crate) fn client(loopback: bool) -> Result<Client, AuthError> {
    let mut builder = Client::builder()
        .redirect(redirect::Policy::none())
        .timeout(REQUEST_TIMEOUT)
        .connect_timeout(Duration::from_secs(10))
        .user_agent(concat!("saya/", env!("CARGO_PKG_VERSION")));
    if loopback {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|_| AuthError::Network("the HTTP client could not be built".to_owned()))
}

/// Whether `url` names this machine: `localhost` or a loopback literal, the
/// same set the configuration allows plain `http` for.
pub(crate) fn is_loopback(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(name)) => name == "localhost",
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// One response, reduced to what sign-in reads.
pub(super) struct Reply {
    pub(super) status: StatusCode,
    pub(super) headers: HeaderMap,
    pub(super) body: Vec<u8>,
}

impl Reply {
    /// The `WWW-Authenticate` challenge, when the server sent one.
    pub(super) fn challenge(&self) -> Option<&str> {
        self.headers.get(WWW_AUTHENTICATE)?.to_str().ok()
    }
}

/// Sends `request` and reads at most `cap` bytes of the answer.
pub(super) async fn send(request: RequestBuilder, cap: usize) -> Result<Reply, AuthError> {
    let mut response = request.send().await.map_err(|error| network(&error))?;
    let status = response.status();
    let headers = response.headers().clone();
    if response
        .content_length()
        .is_some_and(|length| length > cap as u64)
    {
        return Err(AuthError::Protocol(too_large()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| network(&error))? {
        if body.len() + chunk.len() > cap {
            return Err(AuthError::Protocol(too_large()));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Reply {
        status,
        headers,
        body,
    })
}

fn too_large() -> String {
    "an authorization response was larger than Saya reads".to_owned()
}

/// A transport failure as a fixed phrase: the error's own text would name the
/// URL, and a URL may carry a query.
pub(crate) fn network(error: &reqwest::Error) -> AuthError {
    AuthError::Network(
        if error.is_timeout() {
            "the server did not answer in time"
        } else if error.is_connect() {
            "could not connect to the server"
        } else {
            "the request to the server failed"
        }
        .to_owned(),
    )
}
