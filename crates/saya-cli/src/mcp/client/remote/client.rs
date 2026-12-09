//! The HTTP client one remote server's requests go through.

use std::time::Duration;

use reqwest::{Client, redirect};
use url::Url;

use crate::mcp::client::bounds::MAX_REMOTE_REDIRECTS;
use crate::mcp::oauth;

/// The HTTP client for the MCP endpoint: same-origin redirects only.
pub(super) fn build_client(url: &Url) -> Result<Client, String> {
    let policy = redirect::Policy::custom(|attempt| {
        let same_origin = attempt
            .previous()
            .first()
            .is_some_and(|first| first.origin() == attempt.url().origin());
        if same_origin && attempt.previous().len() < MAX_REMOTE_REDIRECTS {
            attempt.follow()
        } else {
            // The 3xx itself comes back and is reported; nothing is sent on.
            attempt.stop()
        }
    });
    let mut builder = Client::builder()
        .redirect(policy)
        .connect_timeout(Duration::from_secs(10))
        .user_agent(concat!("saya/", env!("CARGO_PKG_VERSION")));
    if oauth::is_loopback(url) {
        builder = builder.no_proxy();
        if url.host_str() == Some("localhost") {
            // `localhost` is pinned to the loopback address rather than left to
            // the resolver: plain http is allowed here only because it cannot
            // leave this machine, and a hosts-file entry must not change that.
            builder = builder.resolve("localhost", std::net::SocketAddr::from(([127, 0, 0, 1], 0)));
        }
    }
    builder
        .build()
        .map_err(|_| "the HTTP client could not be built".to_owned())
}
