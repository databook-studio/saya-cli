//! Google Application Default Credentials for Vertex AI: the `authorized_user`
//! file `gcloud auth application-default login` writes, exchanged for an
//! access token with the OAuth2 refresh-token grant.
//!
//! A service-account key is `gcp_service_account`'s; `GoogleCredentials` picks
//! between the two. The token host is fixed to Google's unless the
//! operator states one (a loopback fake in a test): the file's own `token_uri`
//! is never followed, because the request carries the refresh token. The
//! client refuses redirects, bounds the file and the response, and sets a
//! deadline. Nothing here prints a credential, and error text is fixed.

use super::{
    auth::{AccessToken, Secret, TokenSource},
    entra::MAX_TOKEN_RESPONSE_BYTES,
    http::read_json,
};
use crate::ProviderError;
use async_trait::async_trait;
use serde::Deserialize;
use std::{io::Read, path::Path, time::Duration};

/// Google's token host; the endpoint is `{host}/token`.
pub const DEFAULT_GOOGLE_TOKEN_HOST: &str = "https://oauth2.googleapis.com";
/// The largest credentials file read, in bytes.
pub(crate) const MAX_ADC_FILE_BYTES: usize = 64 * 1024;
/// The whole token exchange, connect to last byte.
const TOKEN_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

const SIGN_IN_HINT: &str = "run `gcloud auth application-default login`";

/// The refresh-token grant of an `authorized_user` credentials file.
pub struct GoogleAuthorizedUser {
    client: reqwest::Client,
    token_url: String,
    client_id: String,
    client_secret: Secret,
    refresh_token: Secret,
    quota_project: Option<String>,
}

impl std::fmt::Debug for GoogleAuthorizedUser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GoogleAuthorizedUser(<redacted>)")
    }
}

#[derive(Deserialize)]
struct AdcFile {
    #[serde(rename = "type")]
    kind: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
    refresh_token: Option<String>,
    quota_project_id: Option<String>,
}

/// Reads a credentials file, at most [`MAX_ADC_FILE_BYTES`].
pub(crate) fn read_bounded(path: &Path) -> Result<Vec<u8>, ProviderError> {
    let unreadable = || {
        ProviderError::Configuration(format!(
            "cannot read the Application Default Credentials file {}",
            path.display()
        ))
    };
    let file = std::fs::File::open(path).map_err(|_| unreadable())?;
    let mut bytes = Vec::new();
    file.take(MAX_ADC_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unreadable())?;
    if bytes.len() > MAX_ADC_FILE_BYTES {
        return Err(ProviderError::Configuration(format!(
            "the Application Default Credentials file {} is larger than {} KiB",
            path.display(),
            MAX_ADC_FILE_BYTES / 1024
        )));
    }
    Ok(bytes)
}

impl GoogleAuthorizedUser {
    /// Reads `path` (at most [`MAX_ADC_FILE_BYTES`]) and parses it.
    /// `token_host` defaults to Google's.
    pub fn from_file(path: &Path, token_host: Option<&str>) -> Result<Self, ProviderError> {
        let bytes = read_bounded(path)?;
        Self::from_json(&bytes, token_host)
    }

    /// Parses the credentials JSON. A `service_account` key is refused here; see `GoogleCredentials`.
    pub fn from_json(bytes: &[u8], token_host: Option<&str>) -> Result<Self, ProviderError> {
        Self::with_timeout(bytes, token_host, TOKEN_REQUEST_TIMEOUT)
    }

    pub(crate) fn with_timeout(
        bytes: &[u8],
        token_host: Option<&str>,
        timeout: Duration,
    ) -> Result<Self, ProviderError> {
        let invalid = |text: &str| ProviderError::Configuration(text.to_owned());
        let file: AdcFile = serde_json::from_slice(bytes)
            .map_err(|_| invalid("the Application Default Credentials file is not valid JSON"))?;
        match file.kind.as_deref() {
            Some("authorized_user") => {}
            Some("service_account") => {
                return Err(invalid(
                    "the file is a service_account key, not an authorized_user file; load it \
                     with GoogleCredentials",
                ));
            }
            _ => {
                return Err(invalid(
                    "the Application Default Credentials file is not an authorized_user or service_account file",
                ));
            }
        }
        let present = |value: Option<String>| value.filter(|value| !value.trim().is_empty());
        let (Some(client_id), Some(client_secret), Some(refresh_token)) = (
            present(file.client_id),
            present(file.client_secret),
            present(file.refresh_token),
        ) else {
            return Err(invalid(
                "the Application Default Credentials file is missing client_id, \
                 client_secret or refresh_token",
            ));
        };
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(timeout)
            .build()
            .map_err(|_| ProviderError::Configuration("HTTP client unavailable".into()))?;
        let host = token_host
            .unwrap_or(DEFAULT_GOOGLE_TOKEN_HOST)
            .trim_end_matches('/');
        Ok(Self {
            client,
            token_url: format!("{host}/token"),
            client_id,
            client_secret: Secret::new(client_secret),
            refresh_token: Secret::new(refresh_token),
            quota_project: present(file.quota_project_id),
        })
    }

    /// The quota project the file states (`quota_project_id`), if any. It is a
    /// project name, not a credential.
    pub fn quota_project(&self) -> Option<&str> {
        self.quota_project.as_deref()
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    token_type: String,
    expires_in: u64,
}

#[async_trait]
impl TokenSource for GoogleAuthorizedUser {
    async fn fetch(&self) -> Result<AccessToken, ProviderError> {
        let response = self
            .client
            .post(&self.token_url)
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", self.client_id.as_str()),
                ("client_secret", self.client_secret.expose()),
                ("refresh_token", self.refresh_token.expose()),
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
                    "Google refused the refresh token (HTTP {code}): {SIGN_IN_HINT} again"
                )),
                429 | 500..=599 => ProviderError::Unavailable(format!(
                    "the Google token endpoint is unavailable (HTTP {code})"
                )),
                _ => ProviderError::Request(format!(
                    "the Google token endpoint answered the refresh with HTTP {code}"
                )),
            });
        }
        let token: TokenResponse = read_json(response, MAX_TOKEN_RESPONSE_BYTES).await?;
        if !token.token_type.eq_ignore_ascii_case("bearer") {
            return Err(ProviderError::InvalidResponse);
        }
        AccessToken::new(token.access_token, Duration::from_secs(token.expires_in))
    }
}
