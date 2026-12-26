//! One remote server's HTTP exchange: a POST per JSON-RPC message, answered
//! with JSON or an event stream.
//!
//! This runs on the transport's worker, one request at a time. Everything the
//! server sends back is bounded as it arrives — the declared length is checked
//! first, then every decoded chunk against a running total — so a server that
//! streams forever, or a compressed body that inflates, costs the cap and no
//! more.
//!
//! Credentials: the configured headers and the bearer token ride on requests to
//! the server's origin only. Redirects are followed within that origin and
//! never beyond it, so no header can be carried to a host the operator did not
//! name. Error text is built from fixed phrases and the HTTP status; the URL,
//! the headers, and the body of an error response are never repeated.

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use reqwest::{Client, Response, StatusCode};
use url::Url;

use super::body::{describe, read_json, read_stream};
use super::client::build_client;
use super::resume;
use crate::mcp::client::bounds::{MAX_SESSION_ID_BYTES, SESSION_END_TIMEOUT};
use crate::mcp::oauth::{self, SignInFlag, TokenProvider};

const SESSION_HEADER: &str = "mcp-session-id";
const VERSION_HEADER: &str = "mcp-protocol-version";

pub(super) struct Wire {
    client: Client,
    /// The client sign-in refreshes go through: no redirects, no configured
    /// header.
    auth_client: Client,
    url: Url,
    name: String,
    headers: HeaderMap,
    provider: Option<Arc<TokenProvider>>,
    flag: SignInFlag,
    pub(super) session: Option<HeaderValue>,
    version: Option<HeaderValue>,
    /// Whether an `initialize` has been sent: a lost session can be started
    /// again only after one.
    pub(super) initialized: bool,
    /// The last id a fresh `initialize` took on a re-initialise.
    pub(super) resume_id: u64,
}

impl Wire {
    pub(super) fn new(
        name: &str,
        url: Url,
        headers: HeaderMap,
        provider: Option<Arc<TokenProvider>>,
        flag: SignInFlag,
    ) -> Result<Self, String> {
        let loopback = oauth::is_loopback(&url);
        Ok(Self {
            client: build_client(&url)?,
            auth_client: oauth::client(loopback).map_err(|error| error.to_string())?,
            url,
            name: name.to_owned(),
            headers,
            provider,
            flag,
            session: None,
            version: None,
            initialized: false,
            resume_id: super::resume::FIRST_RESUME_ID,
        })
    }

    /// Records the revision the server settled on, for later requests.
    pub(super) fn set_version(&mut self, version: &str) {
        let well_formed = version.len() == 10
            && version.bytes().enumerate().all(|(at, b)| {
                if at == 4 || at == 7 {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            });
        if well_formed && let Ok(value) = HeaderValue::from_str(version) {
            self.version = Some(value);
        }
    }

    /// Sends one message. With an `id`, returns the reply to it; without one
    /// (a notification), returns once the server has accepted it.
    pub(super) async fn post(
        &mut self,
        frame: &[u8],
        id: Option<u64>,
        timeout: Duration,
    ) -> Result<Option<Vec<u8>>, String> {
        tokio::time::timeout(timeout, self.post_unbounded(frame, id))
            .await
            .unwrap_or_else(|_| {
                Err(format!(
                    "the server did not answer within {} ms",
                    timeout.as_millis()
                ))
            })
    }

    async fn post_unbounded(
        &mut self,
        frame: &[u8],
        id: Option<u64>,
    ) -> Result<Option<Vec<u8>>, String> {
        let mut token = match &self.provider {
            Some(provider) => Some(
                provider
                    .access_token(&self.auth_client)
                    .await
                    .map_err(|error| error.to_string())?,
            ),
            None => None,
        };
        if resume::initialize_id(frame).is_some() {
            self.initialized = true;
        }
        let mut renewed = false;
        let mut resumed = false;
        loop {
            let response = self.send(frame, token.as_deref()).await?;
            if response.status() == StatusCode::NOT_FOUND && self.session.is_some() && !resumed {
                // The server forgot the session: start one, retry once.
                self.session = None;
                self.resume(token.as_deref()).await?;
                resumed = true;
                continue;
            }
            if response.status() != StatusCode::UNAUTHORIZED {
                return self.accept(response, id).await;
            }
            let Some(provider) = &self.provider else {
                self.flag.refuse();
                return Err("the server rejected the configured credentials (HTTP 401)".to_owned());
            };
            if renewed {
                provider.rejected();
                return Err(format!(
                    "the server rejected the sign-in: run `saya mcp login {}`",
                    self.name
                ));
            }
            let rejected = token.take().unwrap_or_default();
            token = Some(
                provider
                    .renew(&self.auth_client, &rejected)
                    .await
                    .map_err(|error| error.to_string())?,
            );
            renewed = true;
        }
    }

    pub(super) async fn send(&self, frame: &[u8], token: Option<&str>) -> Result<Response, String> {
        let mut request = self
            .client
            .post(self.url.clone())
            .headers(self.headers.clone())
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json, text/event-stream")
            .body(frame.to_vec());
        if let Some(session) = &self.session {
            request = request.header(SESSION_HEADER, session.clone());
        }
        if let Some(version) = &self.version {
            request = request.header(VERSION_HEADER, version.clone());
        }
        if let Some(token) = token {
            request = request.header(AUTHORIZATION, bearer(token)?);
        }
        request.send().await.map_err(|error| describe(&error))
    }

    /// Reads the answer to one POST.
    pub(super) async fn accept(
        &mut self,
        response: Response,
        id: Option<u64>,
    ) -> Result<Option<Vec<u8>>, String> {
        let status = response.status();
        if status.is_redirection() {
            return Err(
                "the server redirected the request away from its own origin, which Saya does \
                 not follow"
                    .to_owned(),
            );
        }
        if status == StatusCode::NOT_FOUND && self.session.is_some() {
            self.session = None;
            return Err("the server ended the session (HTTP 404)".to_owned());
        }
        if !status.is_success() {
            return Err(format!("the server answered HTTP {}", status.as_u16()));
        }
        self.keep_session(response.headers());
        let Some(id) = id else {
            return Ok(None);
        };
        let kind = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(|value| {
                value
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase()
            })
            .unwrap_or_default();
        match kind.as_str() {
            "application/json" => read_json(response, id).await.map(Some),
            "text/event-stream" => read_stream(response, id).await.map(Some),
            _ => Err("the server answered with a content type Saya does not read".to_owned()),
        }
    }

    /// The session id, kept the first time a server states one.
    fn keep_session(&mut self, headers: &HeaderMap) {
        if self.session.is_some() {
            return;
        }
        let Some(value) = headers.get(SESSION_HEADER) else {
            return;
        };
        let visible = value.len() <= MAX_SESSION_ID_BYTES
            && !value.as_bytes().is_empty()
            && value.as_bytes().iter().all(|b| (0x21..=0x7e).contains(b));
        if visible {
            let mut kept = value.clone();
            kept.set_sensitive(true);
            self.session = Some(kept);
        }
    }

    /// Tells the server the session is over, once, with a short deadline. A
    /// server that does not support it (HTTP 405) or does not answer is no
    /// loss: sessions expire on their own.
    pub(super) async fn end_session(&mut self) {
        let Some(session) = self.session.take() else {
            return;
        };
        let mut request = self
            .client
            .delete(self.url.clone())
            .headers(self.headers.clone())
            .header(SESSION_HEADER, session)
            .timeout(SESSION_END_TIMEOUT);
        if let Some(provider) = &self.provider
            && let Ok(value) = bearer(&provider.current())
        {
            request = request.header(AUTHORIZATION, value);
        }
        let _ = request.send().await;
    }
}

fn bearer(token: &str) -> Result<HeaderValue, String> {
    let mut value = HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| "the access token cannot be sent as a header".to_owned())?;
    value.set_sensitive(true);
    Ok(value)
}

/// A configured header as a request header. The value is marked sensitive so
/// no debug output of a request can show it.
pub(super) fn header(name: &str, value: &str) -> Result<(HeaderName, HeaderValue), String> {
    let header_name = HeaderName::from_bytes(name.as_bytes())
        .map_err(|_| format!("header {name} is not a valid header name"))?;
    let mut header_value = HeaderValue::from_str(value)
        .map_err(|_| format!("header {name} has a value that cannot be sent"))?;
    header_value.set_sensitive(true);
    Ok((header_name, header_value))
}
