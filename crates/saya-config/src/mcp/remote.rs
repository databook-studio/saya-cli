//! Remote (HTTP) `[mcp_servers]` entries: the rules that make a URL safe to
//! hand the model's arguments to.
//!
//! A remote server receives every argument of every call and returns text the
//! model reads, so where it lives and how it is reached are security settings.
//! Three rules are stated here and nowhere else:
//!
//! - **HTTPS, or loopback.** Plain `http` is accepted only for `localhost`, an
//!   IPv4 `127.0.0.0/8` address, or `::1` — a literal that cannot name another
//!   machine. A lookalike (`127.0.0.1.evil.example`) is a different host and
//!   is refused; so is anything that embeds credentials, which would put a
//!   secret in the file and in every diagnostic that prints the URL.
//! - **Headers are references.** The names must be plain HTTP tokens and may
//!   not be one the transport owns (`Host`, `Content-Type`, the session id…),
//!   so a configuration cannot reshape the protocol.
//! - **No sign-in beside a hand-written credential.** With `auth = "oauth"` the
//!   transport sends the `Authorization` header itself; a configured one would
//!   either be overwritten or leak beside it.
//!
//! No message here repeats the URL: a query string may carry a credential.

use std::collections::BTreeMap;

use saya_types::SecretRef;
use serde::Deserialize;
use url::{Host, Url};

/// The URL's byte ceiling.
pub const MAX_MCP_URL_BYTES: usize = 2048;

/// How many headers one remote server may be given.
pub const MAX_MCP_HEADERS: usize = 16;

const MAX_HEADER_NAME_BYTES: usize = 64;

/// Headers the transport owns. Lowercase.
const RESERVED_HEADERS: &[&str] = &[
    "host",
    "content-length",
    "content-type",
    "accept",
    "accept-encoding",
    "mcp-session-id",
    "mcp-protocol-version",
    "last-event-id",
    "transfer-encoding",
    "connection",
    "upgrade",
    "te",
    "trailer",
    "proxy-authorization",
];

/// The sign-in schemes `auth` names.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum McpAuthFile {
    /// OAuth 2.1 authorization code with PKCE.
    Oauth,
}

/// A remote server, validated.
#[derive(Clone, PartialEq)]
pub struct RemoteMcpServer {
    pub(crate) url: String,
    pub(crate) headers: BTreeMap<String, SecretRef>,
    pub(crate) oauth: bool,
    pub(crate) oauth_client_id: Option<String>,
    pub(crate) oauth_client_secret: Option<SecretRef>,
}

/// A static client id's byte ceiling, far above any real one.
pub(crate) const MAX_CLIENT_ID_BYTES: usize = 512;

/// `Debug` shows the origin and path only: a query string may carry a
/// credential, and a debug dump is the way one would reach a log.
impl std::fmt::Debug for RemoteMcpServer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let shown = Url::parse(&self.url).map_or_else(
            |_| "(unparsable)".to_owned(),
            |url| format!("{}{}", url.origin().ascii_serialization(), url.path()),
        );
        formatter
            .debug_struct("RemoteMcpServer")
            .field("url", &shown)
            .field("headers", &self.headers.keys().collect::<Vec<_>>())
            .field("oauth", &self.oauth)
            .field("oauth_client_id", &self.oauth_client_id.is_some())
            .field("oauth_client_secret", &self.oauth_client_secret.is_some())
            .finish()
    }
}

impl RemoteMcpServer {
    /// The endpoint, normalised. Never printed whole: report the server's name.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Extra request headers, as references. Resolved only at connect time.
    pub fn headers(&self) -> &BTreeMap<String, SecretRef> {
        &self.headers
    }

    /// Whether the server is signed in to with `saya mcp login`.
    pub fn oauth(&self) -> bool {
        self.oauth
    }

    /// The pre-registered client id, when the server has no registration.
    pub fn oauth_client_id(&self) -> Option<&str> {
        self.oauth_client_id.as_deref()
    }

    /// The reference to the client secret. Resolved only at sign-in and refresh.
    pub fn oauth_client_secret(&self) -> Option<&SecretRef> {
        self.oauth_client_secret.as_ref()
    }
}

/// Whether `raw` is a URL an MCP endpoint may use: the one rule the server's
/// own URL and every endpoint an authorization server advertises share.
pub fn check_mcp_url(raw: &str) -> Result<(), String> {
    parse_endpoint(raw).map(|_| ())
}

pub(crate) fn parse_endpoint(raw: &str) -> Result<Url, String> {
    if raw.len() > MAX_MCP_URL_BYTES {
        return Err(format!("is longer than {MAX_MCP_URL_BYTES} bytes"));
    }
    let url = Url::parse(raw).map_err(|_| "is not an absolute URL".to_owned())?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("embeds a user name or password: put credentials in `headers`".to_owned());
    }
    if url.fragment().is_some() {
        return Err("carries a `#fragment`, which is never sent".to_owned());
    }
    let Some(host) = url.host() else {
        return Err("names no host".to_owned());
    };
    match url.scheme() {
        "https" => Ok(url),
        "http" if is_loopback(&host) => Ok(url),
        "http" => Err(
            "uses plain http away from the loopback interface: use https (http is accepted \
             only for localhost, 127.0.0.0/8 and ::1)"
                .to_owned(),
        ),
        _ => Err("must use https".to_owned()),
    }
}

fn is_loopback(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(name) => *name == "localhost",
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
    }
}

/// The header name rule on its own, for a host that checks before writing.
pub fn check_mcp_header_name(name: &str) -> Result<(), String> {
    check_header_name(name, false)
}

/// One header name: a bounded HTTP token the transport does not own.
pub(crate) fn check_header_name(name: &str, oauth: bool) -> Result<(), String> {
    let token = !name.is_empty()
        && name.len() <= MAX_HEADER_NAME_BYTES
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
    if !token {
        return Err(format!(
            "{name:?} is not a header name: use up to {MAX_HEADER_NAME_BYTES} letters, digits \
             and `-`"
        ));
    }
    let lower = name.to_ascii_lowercase();
    if RESERVED_HEADERS.contains(&lower.as_str()) {
        return Err(format!(
            "{name} is set by Saya itself and cannot be configured"
        ));
    }
    if oauth && lower == "authorization" {
        return Err(format!(
            "{name} conflicts with `auth = \"oauth\"`, which sends the credential itself"
        ));
    }
    Ok(())
}
