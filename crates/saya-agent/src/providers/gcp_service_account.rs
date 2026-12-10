//! Google service-account keys for Vertex AI: the JSON key file's RSA key signs
//! an RS256 assertion that the token endpoint exchanges for an access token
//! (the OAuth2 JWT-bearer grant), as a [`TokenSource`] the cache in `auth.rs`
//! wraps.
//!
//! The key is PKCS#8 PEM, decoded here and signed with `ring`. The endpoint is
//! the file's `token_uri` (or the operator's host), and only `https` or `http`
//! to a loopback address (a fake in a test) is accepted. The client refuses
//! redirects, bounds the response and sets a deadline. Nothing here prints the
//! key, the assertion or a token, and error text is fixed.

use super::{
    auth::{AccessToken, Secret, TokenSource},
    entra::MAX_TOKEN_RESPONSE_BYTES,
    http::read_json,
};
use crate::ProviderError;
use async_trait::async_trait;
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use ring::{
    rand::SystemRandom,
    signature::{RSA_PKCS1_SHA256, RsaKeyPair},
};
use serde::Deserialize;
use serde_json::json;
use std::{
    net::IpAddr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform";
const GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";
const DEFAULT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";
/// How long a signed assertion is valid.
const ASSERTION_LIFETIME_SECS: u64 = 3600;
/// Added to the cache's own one-minute skew so a token is renewed five minutes
/// before it expires.
const EXTRA_SKEW_SECS: u64 = 240;
/// The whole token exchange, connect to last byte.
const TOKEN_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const PEM_BEGIN: &str = "-----BEGIN PRIVATE KEY-----";
const PEM_END: &str = "-----END PRIVATE KEY-----";

/// The JWT-bearer grant of a `service_account` key file.
pub struct GoogleServiceAccount {
    client: reqwest::Client,
    endpoint: String,
    audience: String,
    client_email: String,
    key_id: Option<String>,
    key: RsaKeyPair,
    quota_project: Option<String>,
}

impl std::fmt::Debug for GoogleServiceAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GoogleServiceAccount(<redacted>)")
    }
}

#[derive(Deserialize)]
struct KeyFile {
    client_email: Option<String>,
    private_key: Option<String>,
    private_key_id: Option<String>,
    token_uri: Option<String>,
    quota_project_id: Option<String>,
}

fn invalid(text: &str) -> ProviderError {
    ProviderError::Configuration(text.to_owned())
}

/// The DER of a PKCS#8 PEM private key; no input byte reaches an error.
fn pem_to_der(pem: &str) -> Result<Vec<u8>, ProviderError> {
    let bad = || invalid("the service-account private_key is not a PKCS#8 PEM RSA key");
    let body = pem
        .trim()
        .strip_prefix(PEM_BEGIN)
        .and_then(|rest| rest.strip_suffix(PEM_END))
        .ok_or_else(bad)?;
    let body: String = body.split_whitespace().collect();
    STANDARD.decode(body).map_err(|_| bad())
}

/// Only `https`, or `http` to a loopback address, without credentials.
fn checked_endpoint(uri: &str) -> Result<String, ProviderError> {
    let bad =
        || invalid("the service-account token_uri must be https (or http to a loopback host)");
    let url = reqwest::Url::parse(uri).map_err(|_| bad())?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(bad());
    }
    let host = url.host_str().ok_or_else(bad)?;
    let loopback = host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    match url.scheme() {
        "https" => Ok(url.to_string()),
        "http" if loopback => Ok(url.to_string()),
        _ => Err(bad()),
    }
}

/// How long the cache may keep a token that lives `expires_in` seconds.
pub(crate) fn cache_lifetime(expires_in: u64) -> Duration {
    Duration::from_secs(expires_in.saturating_sub(EXTRA_SKEW_SECS).max(1))
}

impl GoogleServiceAccount {
    /// Parses the key file's JSON. `token_host`, when stated, replaces the
    /// file's `token_uri` as `{host}/token`.
    pub fn from_json(bytes: &[u8], token_host: Option<&str>) -> Result<Self, ProviderError> {
        Self::with_timeout(bytes, token_host, TOKEN_REQUEST_TIMEOUT)
    }

    pub(crate) fn with_timeout(
        bytes: &[u8],
        token_host: Option<&str>,
        timeout: Duration,
    ) -> Result<Self, ProviderError> {
        let file: KeyFile = serde_json::from_slice(bytes)
            .map_err(|_| invalid("the Application Default Credentials file is not valid JSON"))?;
        let present = |value: Option<String>| value.filter(|value| !value.trim().is_empty());
        let (Some(client_email), Some(pem)) = (present(file.client_email), file.private_key) else {
            return Err(invalid(
                "the service-account key file is missing client_email or private_key",
            ));
        };
        let audience = present(file.token_uri).unwrap_or_else(|| DEFAULT_TOKEN_URI.to_owned());
        let endpoint = match token_host {
            Some(host) => checked_endpoint(&format!("{}/token", host.trim_end_matches('/')))?,
            None => checked_endpoint(&audience)?,
        };
        let key = RsaKeyPair::from_pkcs8(&pem_to_der(&pem)?)
            .map_err(|_| invalid("the service-account private_key is not a usable RSA key"))?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(timeout)
            .build()
            .map_err(|_| ProviderError::Configuration("HTTP client unavailable".into()))?;
        Ok(Self {
            client,
            endpoint,
            audience,
            client_email,
            key_id: present(file.private_key_id),
            key,
            quota_project: present(file.quota_project_id),
        })
    }

    /// The quota project the file states (`quota_project_id`), if any. It is a
    /// project name, not a credential.
    pub fn quota_project(&self) -> Option<&str> {
        self.quota_project.as_deref()
    }

    /// The signed assertion; a secret for as long as it is valid.
    fn assertion(&self) -> Result<Secret, ProviderError> {
        let failed =
            || ProviderError::Request("could not sign the service-account assertion".into());
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| failed())?
            .as_secs();
        let mut header = json!({"alg": "RS256", "typ": "JWT"});
        if let Some(kid) = &self.key_id {
            header["kid"] = json!(kid);
        }
        let claims = json!({
            "iss": self.client_email,
            "sub": self.client_email,
            "aud": self.audience,
            "scope": SCOPE,
            "iat": now,
            "exp": now + ASSERTION_LIFETIME_SECS,
        });
        let part = |value: &serde_json::Value| {
            serde_json::to_vec(value).map(|bytes| URL_SAFE_NO_PAD.encode(bytes))
        };
        let message = format!(
            "{}.{}",
            part(&header).map_err(|_| failed())?,
            part(&claims).map_err(|_| failed())?
        );
        let mut signature = vec![0; self.key.public().modulus_len()];
        self.key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                message.as_bytes(),
                &mut signature,
            )
            .map_err(|_| failed())?;
        Ok(Secret::new(format!(
            "{message}.{}",
            URL_SAFE_NO_PAD.encode(signature)
        )))
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    token_type: String,
    expires_in: u64,
}

#[async_trait]
impl TokenSource for GoogleServiceAccount {
    async fn fetch(&self) -> Result<AccessToken, ProviderError> {
        let assertion = self.assertion()?;
        let response = self
            .client
            .post(&self.endpoint)
            .form(&[
                ("grant_type", GRANT_TYPE),
                ("assertion", assertion.expose()),
            ])
            .send()
            .await
            .map_err(|_| {
                ProviderError::Unavailable("could not reach the Google token endpoint".into())
            })?;
        let status = response.status();
        if !status.is_success() {
            let code = status.as_u16();
            return Err(match code {
                400 | 401 => ProviderError::Request(format!(
                    "Google refused the service-account key (HTTP {code}); check the key file \
                     and that the account is enabled"
                )),
                429 | 500..=599 => ProviderError::Unavailable(format!(
                    "the Google token endpoint is unavailable (HTTP {code})"
                )),
                _ => ProviderError::Request(format!(
                    "the Google token endpoint answered the assertion with HTTP {code}"
                )),
            });
        }
        let token: TokenResponse = read_json(response, MAX_TOKEN_RESPONSE_BYTES).await?;
        if !token.token_type.eq_ignore_ascii_case("bearer") || token.expires_in == 0 {
            return Err(ProviderError::InvalidResponse);
        }
        AccessToken::new(token.access_token, cache_lifetime(token.expires_in))
    }
}
