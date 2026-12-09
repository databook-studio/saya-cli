//! Microsoft Entra ID sign-in for Azure OpenAI: the OAuth2 client-credentials
//! grant, as a [`TokenSource`] the cache in `auth.rs` wraps.
//!
//! The authority is configurable (a sovereign cloud, or a loopback fake in a
//! test); the request carries the client secret, so the client refuses
//! redirects, bounds the response and sets a deadline. Nothing here prints a
//! credential, and the error text is fixed.

use super::{
    auth::{AccessToken, Secret, TokenSource},
    http::read_json,
    url_style::encode_component,
};
use crate::ProviderError;
use async_trait::async_trait;
use serde::Deserialize;
use std::time::Duration;

/// The public Entra authority.
pub const DEFAULT_AUTHORITY: &str = "https://login.microsoftonline.com";
/// The scope of the Azure OpenAI / Cognitive Services resource.
pub const DEFAULT_SCOPE: &str = "https://cognitiveservices.azure.com/.default";
/// The largest token response read, in bytes.
pub(crate) const MAX_TOKEN_RESPONSE_BYTES: usize = 64 * 1024;
/// The whole token exchange, connect to last byte.
const TOKEN_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// A client-credentials grant against one tenant.
pub struct EntraClientCredentials {
    client: reqwest::Client,
    token_url: String,
    client_id: String,
    client_secret: Secret,
    scope: String,
}

impl std::fmt::Debug for EntraClientCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EntraClientCredentials(<redacted>)")
    }
}

impl EntraClientCredentials {
    /// `authority_host` and `scope` default to the public cloud's.
    pub fn new(
        authority_host: Option<&str>,
        tenant_id: &str,
        client_id: &str,
        client_secret: Secret,
        scope: Option<&str>,
    ) -> Result<Self, ProviderError> {
        Self::with_timeout(
            authority_host,
            tenant_id,
            client_id,
            client_secret,
            scope,
            TOKEN_REQUEST_TIMEOUT,
        )
    }

    pub(crate) fn with_timeout(
        authority_host: Option<&str>,
        tenant_id: &str,
        client_id: &str,
        client_secret: Secret,
        scope: Option<&str>,
        timeout: Duration,
    ) -> Result<Self, ProviderError> {
        if tenant_id.trim().is_empty() || client_id.trim().is_empty() {
            return Err(ProviderError::configuration(
                "Microsoft Entra ID needs a tenant_id and a client_id",
            ));
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(timeout)
            .build()
            .map_err(|_| ProviderError::Configuration("HTTP client unavailable".into()))?;
        let authority = authority_host
            .unwrap_or(DEFAULT_AUTHORITY)
            .trim_end_matches('/');
        Ok(Self {
            client,
            token_url: format!(
                "{authority}/{}/oauth2/v2.0/token",
                encode_component(tenant_id)
            ),
            client_id: client_id.to_owned(),
            client_secret,
            scope: scope.unwrap_or(DEFAULT_SCOPE).to_owned(),
        })
    }
}

/// `expires_in` is a number on the v2 endpoint and a string on older ones.
#[derive(Deserialize)]
#[serde(untagged)]
enum Seconds {
    Number(u64),
    Text(String),
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    token_type: String,
    expires_in: Seconds,
}

#[async_trait]
impl TokenSource for EntraClientCredentials {
    async fn fetch(&self) -> Result<AccessToken, ProviderError> {
        let response = self
            .client
            .post(&self.token_url)
            .form(&[
                ("grant_type", "client_credentials"),
                ("client_id", self.client_id.as_str()),
                ("client_secret", self.client_secret.expose()),
                ("scope", self.scope.as_str()),
            ])
            .send()
            .await
            .map_err(|_| {
                ProviderError::Unavailable(
                    "could not reach the Microsoft Entra ID token endpoint".into(),
                )
            })?;
        let status = response.status();
        if !status.is_success() {
            let code = status.as_u16();
            return Err(match code {
                400 | 401 => ProviderError::Request(format!(
                    "Microsoft Entra ID refused the sign-in (HTTP {code}): \
                     check tenant_id, client_id and the client secret"
                )),
                429 | 500..=599 => ProviderError::Unavailable(format!(
                    "Microsoft Entra ID is unavailable (HTTP {code})"
                )),
                _ => ProviderError::Request(format!(
                    "Microsoft Entra ID answered the token request with HTTP {code}"
                )),
            });
        }
        let token: TokenResponse = read_json(response, MAX_TOKEN_RESPONSE_BYTES).await?;
        if !token.token_type.eq_ignore_ascii_case("bearer") {
            return Err(ProviderError::InvalidResponse);
        }
        let seconds = match token.expires_in {
            Seconds::Number(seconds) => seconds,
            Seconds::Text(text) => text
                .trim()
                .parse()
                .map_err(|_| ProviderError::InvalidResponse)?,
        };
        AccessToken::new(token.access_token, Duration::from_secs(seconds))
    }
}
