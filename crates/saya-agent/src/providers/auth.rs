//! The request-authentication seam shared by the cloud routes.
//!
//! Existing adapters keep their own header code; a route that needs a
//! credential shape they do not have (a vendor key header, a bearer token that
//! expires) goes through [`RequestAuth`]. Secrets live in [`Secret`], which
//! never prints, and a token source is awaited once before the request is
//! built so the synchronous `build` closure the transport re-runs per attempt
//! only ever applies a ready header.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the first provider to take a RequestAuth lands next"
    )
)]

use crate::{ControlledProviderError, ProviderError};
use async_trait::async_trait;
use reqwest::{
    RequestBuilder,
    header::{AUTHORIZATION, HeaderName, HeaderValue},
};
use std::{fmt, future::Future, sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::Instant};

/// How long before its stated expiry a token stops being reused.
pub(crate) const TOKEN_SKEW: Duration = Duration::from_secs(60);
/// The longest lifetime a token source may claim; a longer claim is clamped.
pub(crate) const MAX_TOKEN_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);
/// The largest token accepted from a source, in bytes.
pub(crate) const MAX_TOKEN_BYTES: usize = 16 * 1024;
/// The deadline for one token fetch, whatever the source does.
pub(crate) const TOKEN_FETCH_TIMEOUT: Duration = Duration::from_secs(30);

/// Whether a failure is the provider refusing the credential, so a fresh one
/// is worth a single retry.
pub(crate) trait AuthRejection {
    fn is_auth_rejection(&self) -> bool;
}

impl AuthRejection for ProviderError {
    /// The transport reports a refused credential as `HTTP 401: ...`; only a
    /// 401 qualifies. A 403 is a permission, which a new token will not fix.
    fn is_auth_rejection(&self) -> bool {
        matches!(self, Self::Request(message) if message.starts_with("HTTP 401"))
    }
}

impl AuthRejection for ControlledProviderError {
    fn is_auth_rejection(&self) -> bool {
        matches!(self, Self::Provider(error) if error.is_auth_rejection())
    }
}

/// A credential value. It has no `Display`, and `Debug` shows nothing.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

/// A bearer token and how long its source says it stays valid.
pub struct AccessToken {
    secret: Secret,
    lifetime: Duration,
}

impl AccessToken {
    /// Rejects an empty, oversized or header-unsafe token and a zero
    /// lifetime; clamps a lifetime above [`MAX_TOKEN_LIFETIME`].
    pub fn new(value: impl Into<String>, lifetime: Duration) -> Result<Self, ProviderError> {
        let value = value.into();
        if value.is_empty()
            || value.len() > MAX_TOKEN_BYTES
            || value.bytes().any(|byte| byte.is_ascii_control())
            || lifetime.is_zero()
        {
            return Err(ProviderError::InvalidResponse);
        }
        Ok(Self {
            secret: Secret(value),
            lifetime: lifetime.min(MAX_TOKEN_LIFETIME),
        })
    }
}

impl fmt::Debug for AccessToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccessToken")
            .field("lifetime", &self.lifetime)
            .finish_non_exhaustive()
    }
}

/// Where bearer tokens come from. `fetch` must not log or return the
/// credentials it exchanged; the cache bounds it with a deadline.
#[async_trait]
pub trait TokenSource: Send + Sync {
    async fn fetch(&self) -> Result<AccessToken, ProviderError>;
}

struct Cached {
    secret: Secret,
    refresh_at: Instant,
}

/// A token source with an in-memory expiry cache. One fetch at a time:
/// concurrent callers wait for it instead of stampeding the endpoint.
pub struct TokenCache {
    source: Arc<dyn TokenSource>,
    state: Mutex<Option<Cached>>,
}

impl TokenCache {
    pub fn new(source: Arc<dyn TokenSource>) -> Self {
        Self {
            source,
            state: Mutex::new(None),
        }
    }

    pub(crate) async fn get(&self) -> Result<Secret, ProviderError> {
        let mut state = self.state.lock().await;
        if let Some(cached) = state.as_ref()
            && Instant::now() < cached.refresh_at
        {
            return Ok(cached.secret.clone());
        }
        let token = tokio::time::timeout(TOKEN_FETCH_TIMEOUT, self.source.fetch())
            .await
            .map_err(|_| ProviderError::Unavailable("the token request timed out".into()))??;
        let refresh_at = Instant::now() + token.lifetime.saturating_sub(TOKEN_SKEW);
        *state = Some(Cached {
            secret: token.secret.clone(),
            refresh_at,
        });
        Ok(token.secret)
    }

    /// Drops the cached token when it is still the rejected one, so a token
    /// another request already refreshed is not thrown away.
    pub(crate) async fn invalidate_if(&self, rejected: &Secret) -> bool {
        let mut state = self.state.lock().await;
        if state
            .as_ref()
            .is_some_and(|cached| cached.secret.expose() == rejected.expose())
        {
            *state = None;
            return true;
        }
        false
    }
}

impl fmt::Debug for TokenCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TokenCache(<redacted>)")
    }
}

/// How a request proves who sent it.
#[derive(Clone)]
pub enum RequestAuth {
    /// `Authorization: Bearer <secret>`.
    Bearer(Secret),
    /// A vendor header such as `api-key`.
    Header { name: &'static str, value: Secret },
    /// A bearer token fetched, cached and refreshed once on a 401.
    Token(Arc<TokenCache>),
}

impl fmt::Debug for RequestAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bearer(_) => f.write_str("RequestAuth::Bearer(<redacted>)"),
            Self::Header { name, .. } => write!(f, "RequestAuth::Header({name}: <redacted>)"),
            Self::Token(_) => f.write_str("RequestAuth::Token(<redacted>)"),
        }
    }
}

/// A header ready to apply: what one attempt sends.
#[derive(Clone)]
pub struct ReadyAuth {
    name: HeaderName,
    value: HeaderValue,
    token: Option<Secret>,
}

impl fmt::Debug for ReadyAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ReadyAuth({}: <redacted>)", self.name)
    }
}

impl ReadyAuth {
    pub(crate) fn apply(&self, builder: RequestBuilder) -> RequestBuilder {
        builder.header(self.name.clone(), self.value.clone())
    }
}

impl RequestAuth {
    pub fn bearer(secret: impl Into<String>) -> Self {
        Self::Bearer(Secret::new(secret))
    }

    pub fn header(name: &'static str, secret: impl Into<String>) -> Self {
        Self::Header {
            name,
            value: Secret::new(secret),
        }
    }

    pub fn token(source: Arc<dyn TokenSource>) -> Self {
        Self::Token(Arc::new(TokenCache::new(source)))
    }

    /// Awaits the token when there is one to await.
    pub(crate) async fn ready(&self) -> Result<ReadyAuth, ProviderError> {
        match self {
            Self::Bearer(secret) => ready_header(AUTHORIZATION, "Bearer ", secret, None),
            Self::Header { name, value } => {
                ready_header(HeaderName::from_static(name), "", value, None)
            }
            Self::Token(cache) => {
                let token = cache.get().await?;
                ready_header(AUTHORIZATION, "Bearer ", &token, Some(token.clone()))
            }
        }
    }

    /// Runs `send` with ready auth; when it fails with an authentication
    /// rejection and the credential can change, refreshes once and runs it
    /// again. A second rejection is returned as is.
    pub(crate) async fn send_refreshing<T, E, F, Fut>(&self, mut send: F) -> Result<T, E>
    where
        E: From<ProviderError> + AuthRejection,
        F: FnMut(ReadyAuth) -> Fut,
        Fut: Future<Output = Result<T, E>>,
    {
        let ready = self.ready().await?;
        let result = send(ready.clone()).await;
        let (Self::Token(cache), Err(error), Some(used)) = (self, &result, ready.token.as_ref())
        else {
            return result;
        };
        if !error.is_auth_rejection() {
            return result;
        }
        cache.invalidate_if(used).await;
        send(self.ready().await?).await
    }
}

fn ready_header(
    name: HeaderName,
    prefix: &str,
    secret: &Secret,
    token: Option<Secret>,
) -> Result<ReadyAuth, ProviderError> {
    let mut value = HeaderValue::from_str(&format!("{prefix}{}", secret.expose()))
        .map_err(|_| ProviderError::configuration("the credential is not a valid header value"))?;
    value.set_sensitive(true);
    Ok(ReadyAuth { name, value, token })
}
