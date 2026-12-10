//! How a Bedrock request proves who sent it: a Bedrock API key as a bearer
//! token, or AWS access keys with a SigV4 signature computed per attempt (so a
//! retry carries a fresh `x-amz-date`). Credentials are validated when built,
//! never printed, and the chain that finds them is read only when the Bedrock
//! provider is the one chosen.

use super::{
    auth::Secret,
    aws_credentials::{AwsCredential, AwsCredentialError, resolve_aws_credentials},
    aws_remote::RemoteCredentials,
    aws_sigv4::{SigV4Keys, SigV4Request, sign},
};
use crate::ProviderError;
use reqwest::{
    RequestBuilder,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderName, HeaderValue},
};
use std::{fmt, sync::Arc};

const SERVICE: &str = "bedrock";
const CONTENT_TYPE_JSON: &str = "application/json";

#[derive(Clone)]
enum Credential {
    Bearer(Secret),
    Keys {
        access_key: String,
        secret_key: Secret,
        session_token: Option<Secret>,
    },
    /// Keys fetched on demand from a container endpoint or instance metadata
    /// and cached by the source; [`BedrockAuth::ready`] turns it into `Keys`.
    Remote(Arc<RemoteCredentials>),
}

/// The credential a Bedrock request is sent with.
#[derive(Clone)]
pub struct BedrockAuth(Credential);

impl fmt::Debug for BedrockAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Credential::Bearer(_) => f.write_str("BedrockAuth::Bearer(<redacted>)"),
            Credential::Keys { .. } => f.write_str("BedrockAuth::Keys(<redacted>)"),
            Credential::Remote(_) => f.write_str("BedrockAuth::Remote(<redacted>)"),
        }
    }
}

/// A credential is one non-empty header-safe token; the error never echoes it.
fn checked(value: &str) -> Result<(), ProviderError> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(ProviderError::configuration(
            "an AWS credential is empty or has characters a header cannot carry",
        ));
    }
    Ok(())
}

impl BedrockAuth {
    /// A Bedrock API key, sent as `Authorization: Bearer`.
    pub fn bearer(token: impl Into<String>) -> Result<Self, ProviderError> {
        let token = token.into();
        checked(&token)?;
        Ok(Self(Credential::Bearer(Secret::new(token))))
    }

    /// AWS access keys, signed with SigV4; `session_token` for temporary ones.
    pub fn keys(
        access_key: impl Into<String>,
        secret_key: impl Into<String>,
        session_token: Option<String>,
    ) -> Result<Self, ProviderError> {
        let (access_key, secret_key) = (access_key.into(), secret_key.into());
        checked(&access_key)?;
        checked(&secret_key)?;
        if let Some(token) = session_token.as_deref() {
            checked(token)?;
        }
        Ok(Self(Credential::Keys {
            access_key,
            secret_key: Secret::new(secret_key),
            session_token: session_token.map(Secret::new),
        }))
    }

    /// The first credential the chain finds, with where it came from. Order:
    /// `AWS_BEARER_TOKEN_BEDROCK`, `AWS_ACCESS_KEY_ID` and
    /// `AWS_SECRET_ACCESS_KEY`, static keys of a profile in the shared
    /// credentials file, then the container endpoint, then instance metadata
    /// (IMDSv2; skipped when `AWS_EC2_METADATA_DISABLED=true`). The last two
    /// are not contacted here: the first request fetches and caches them.
    /// SSO and assume-role are not read.
    pub fn from_environment(
        profile: Option<&str>,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<(Self, String), ProviderError> {
        let resolved = match resolve_aws_credentials(profile, env) {
            Ok(resolved) => resolved,
            Err(AwsCredentialError::NotFound { .. }) if remote(env)?.is_some() => {
                let remote = remote(env)?.expect("checked above");
                let source = remote.source_name().to_owned();
                return Ok((Self(Credential::Remote(Arc::new(remote))), source));
            }
            Err(error) => return Err(ProviderError::configuration(error.to_string())),
        };
        let auth = match &resolved.credential {
            AwsCredential::BearerToken(token) => Self::bearer(token.expose()),
            AwsCredential::Keys {
                access_key,
                secret_key,
                session_token,
            } => Self::keys(
                access_key,
                secret_key.expose(),
                session_token
                    .as_ref()
                    .map(|token| token.expose().to_owned()),
            ),
        }?;
        Ok((auth, resolved.source.to_string()))
    }

    /// The credential to sign one request with: itself, or for a remote
    /// source the cached or freshly fetched keys.
    pub(super) async fn ready(&self) -> Result<Self, ProviderError> {
        let Credential::Remote(source) = &self.0 else {
            return Ok(self.clone());
        };
        let keys = source.keys().await?;
        Self::keys(
            keys.access_key,
            keys.secret_key.expose(),
            keys.session_token.map(|token| token.expose().to_owned()),
        )
    }

    /// Adds the body, content type and credential headers for one attempt.
    /// `url` is the exact URL sent, so the signed path is the wire path.
    pub(super) fn apply(
        &self,
        builder: RequestBuilder,
        url: &reqwest::Url,
        region: &str,
        body: &[u8],
        amz_date: &str,
    ) -> RequestBuilder {
        let builder = builder.header(CONTENT_TYPE, CONTENT_TYPE_JSON);
        match &self.0 {
            // Resolved to `Keys` by `ready` before a request is built.
            Credential::Remote(_) => builder,
            Credential::Bearer(token) => builder.header(
                AUTHORIZATION,
                sensitive(&format!("Bearer {}", token.expose())),
            ),
            Credential::Keys {
                access_key,
                secret_key,
                session_token,
            } => {
                let host = match (url.host_str(), url.port()) {
                    (Some(host), Some(port)) => format!("{host}:{port}"),
                    (Some(host), None) => host.to_owned(),
                    (None, _) => String::new(),
                };
                let keys = SigV4Keys::new(
                    access_key,
                    secret_key.expose(),
                    session_token.as_ref().map(Secret::expose),
                );
                let signed = sign(
                    &keys,
                    &SigV4Request {
                        method: "POST",
                        path: url.path(),
                        query: "",
                        host: &host,
                        content_type: Some(CONTENT_TYPE_JSON),
                        body,
                        region,
                        service: SERVICE,
                        amz_date,
                        sign_content_sha256: false,
                    },
                );
                let mut builder = builder
                    .header(HeaderName::from_static("x-amz-date"), signed.amz_date)
                    .header(AUTHORIZATION, sensitive(&signed.authorization));
                // Only present when the signer was asked to sign it.
                if let Some(hash) = signed.content_sha256 {
                    builder = builder.header(HeaderName::from_static("x-amz-content-sha256"), hash);
                }
                match signed.security_token {
                    Some(token) => builder.header(
                        HeaderName::from_static("x-amz-security-token"),
                        sensitive(&token),
                    ),
                    None => builder,
                }
            }
        }
    }
}

/// A header value that debug output and HTTP logging treat as secret. The
/// inputs are validated token characters, so construction cannot fail.
fn sensitive(value: &str) -> HeaderValue {
    let mut header = HeaderValue::from_str(value).unwrap_or_else(|_| HeaderValue::from_static(""));
    header.set_sensitive(true);
    header
}

/// The remote source the environment selects, if any.
fn remote(
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<RemoteCredentials>, ProviderError> {
    RemoteCredentials::from_env(env)
}

/// Where the chain would find credentials, for `saya config doctor`: a source
/// description, or the reason none was found. Never a value, and no endpoint
/// is contacted: a remote source is named as such.
pub fn bedrock_credential_source(
    profile: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    match resolve_aws_credentials(profile, env) {
        Ok(resolved) => Ok(resolved.source.to_string()),
        Err(error @ AwsCredentialError::NotFound { .. }) => match remote(env) {
            Ok(Some(source)) => Ok(format!("{} (not contacted)", source.source_name())),
            Ok(None) => Err(error.to_string()),
            Err(config) => Err(config.to_string()),
        },
        Err(error) => Err(error.to_string()),
    }
}
