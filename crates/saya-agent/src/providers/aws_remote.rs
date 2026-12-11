//! AWS credentials from a container credentials endpoint or EC2 instance
//! metadata, the last links of the standard chain. Nothing here runs unless
//! the Bedrock provider is the one chosen, and nothing is contacted until a
//! request needs a credential.
//!
//! This is provider transport, not an agent tool: the harness fetch policy
//! that refuses link-local addresses is untouched. Each call is bounded: short
//! connect and total timeouts, no retry, no redirect, no proxy, and a capped
//! response. Credentials are cached until five minutes before `Expiration`.
//! No value reaches `Debug`, `Display` or an error.

use super::{
    auth::Secret,
    aws_container::{AuthToken, authorization, container_url, token_from_env},
    aws_date::unix_from_rfc3339,
    aws_imds,
};
use crate::ProviderError;
use reqwest::header::AUTHORIZATION;
use serde::Deserialize;
use std::{
    fmt,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Mutex;

/// The most a credentials response may carry.
pub(crate) const MAX_RESPONSE_BYTES: usize = 64 * 1024;
/// Credentials are refreshed once they are this close to expiring.
const REFRESH_BEFORE_EXPIRY_SECS: u64 = 300;
pub(super) const IMDS_DEFAULT: &str = "http://169.254.169.254";
const IMDS_ENDPOINT_VAR: &str = "AWS_EC2_METADATA_SERVICE_ENDPOINT";

type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Clone, Copy)]
pub(crate) struct Timeouts {
    pub(crate) connect: Duration,
    pub(crate) total: Duration,
}

#[derive(Clone)]
pub(crate) struct RemoteKeys {
    pub(crate) access_key: String,
    pub(crate) secret_key: Secret,
    pub(crate) session_token: Option<Secret>,
}

pub(super) struct Fetched {
    pub(super) keys: RemoteKeys,
    pub(super) expires_unix: u64,
}

enum Spec {
    Container { url: String, token: AuthToken },
    InstanceMetadata { endpoint: String },
}

pub(crate) struct RemoteCredentials {
    spec: Spec,
    timeouts: Timeouts,
    cached: Mutex<Option<Fetched>>,
}

impl fmt::Debug for RemoteCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RemoteCredentials(<redacted>)")
    }
}

impl RemoteCredentials {
    /// The remote source the environment selects: the container endpoint when
    /// its variables are set, else instance metadata unless disabled.
    pub(crate) fn from_env(env: Env<'_>) -> Result<Option<Self>, ProviderError> {
        let get = |key: &str| env(key).filter(|value| !value.trim().is_empty());
        if let Some(url) = container_url(env)? {
            let token = token_from_env(env);
            return Ok(Some(Self::new(
                Spec::Container { url, token },
                Timeouts {
                    connect: Duration::from_secs(2),
                    total: Duration::from_secs(5),
                },
            )));
        }
        if get("AWS_EC2_METADATA_DISABLED")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
        {
            return Ok(None);
        }
        let endpoint = get(IMDS_ENDPOINT_VAR).unwrap_or_else(|| IMDS_DEFAULT.to_owned());
        let parsed = reqwest::Url::parse(endpoint.trim())
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.host().is_some());
        if parsed.is_none() {
            return Err(ProviderError::configuration(format!(
                "{IMDS_ENDPOINT_VAR} is not an http or https URL"
            )));
        }
        Ok(Some(Self::new(
            Spec::InstanceMetadata {
                endpoint: endpoint.trim().trim_end_matches('/').to_owned(),
            },
            Timeouts {
                connect: Duration::from_secs(1),
                total: Duration::from_secs(1),
            },
        )))
    }

    fn new(spec: Spec, timeouts: Timeouts) -> Self {
        Self {
            spec,
            timeouts,
            cached: Mutex::new(None),
        }
    }

    /// Where the credentials come from, for doctor. Never a value.
    pub(crate) fn source_name(&self) -> &'static str {
        match self.spec {
            Spec::Container { .. } => "container endpoint",
            Spec::InstanceMetadata { .. } => "instance metadata",
        }
    }

    #[cfg(test)]
    pub(crate) fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    /// The current keys: cached until five minutes before expiry, one fetch
    /// at a time, fetched again after.
    pub(crate) async fn keys(&self) -> Result<RemoteKeys, ProviderError> {
        let mut cached = self.cached.lock().await;
        if let Some(fetched) = cached.as_ref()
            && now_unix().saturating_add(REFRESH_BEFORE_EXPIRY_SECS) < fetched.expires_unix
        {
            return Ok(fetched.keys.clone());
        }
        let fetched = self.fetch().await?;
        let keys = fetched.keys.clone();
        *cached = Some(fetched);
        Ok(keys)
    }

    async fn fetch(&self) -> Result<Fetched, ProviderError> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            // A metadata address must never be sent through a proxy.
            .no_proxy()
            .connect_timeout(self.timeouts.connect)
            .timeout(self.timeouts.total)
            .build()
            .map_err(|_| ProviderError::configuration("HTTP client unavailable"))?;
        let source = self.source_name();
        match &self.spec {
            Spec::Container { url, token } => {
                let mut request = client.get(url);
                if let Some(value) = authorization(token, source)? {
                    request = request.header(AUTHORIZATION, value);
                }
                let body = get_capped(request, source, "").await?;
                parse_credentials(&body, source)
            }
            Spec::InstanceMetadata { endpoint } => aws_imds::fetch(&client, endpoint, source).await,
        }
    }
}

/// One bounded request: a success status and a body of at most
/// [`MAX_RESPONSE_BYTES`], or an error that names `source` and no body text.
/// `hint` is appended to a refused status.
pub(super) async fn get_capped(
    request: reqwest::RequestBuilder,
    source: &str,
    hint: &str,
) -> Result<Vec<u8>, ProviderError> {
    let transport = |error: &reqwest::Error| {
        let what = if error.is_timeout() {
            "timed out"
        } else {
            "was not reachable"
        };
        ProviderError::Unavailable(format!(
            "AWS credentials from the {source}: the request {what}"
        ))
    };
    let too_large = || {
        ProviderError::Request(format!(
            "AWS credentials from the {source}: response is larger than {MAX_RESPONSE_BYTES} bytes"
        ))
    };
    let mut response = request.send().await.map_err(|error| transport(&error))?;
    if !response.status().is_success() {
        return Err(ProviderError::Request(format!(
            "AWS credentials from the {source}: HTTP {}{hint}",
            response.status().as_u16()
        )));
    }
    if response
        .content_length()
        .is_some_and(|len| len > MAX_RESPONSE_BYTES as u64)
    {
        return Err(too_large());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| transport(&error))? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[derive(Deserialize)]
struct Document {
    #[serde(rename = "Code")]
    code: Option<String>,
    #[serde(rename = "AccessKeyId")]
    access_key_id: Option<String>,
    #[serde(rename = "SecretAccessKey")]
    secret_access_key: Option<String>,
    #[serde(rename = "Token")]
    token: Option<String>,
    #[serde(rename = "Expiration")]
    expiration: Option<String>,
}

/// The credentials document both endpoints return. The error names the
/// source and what is wrong, never the text.
pub(super) fn parse_credentials(body: &[u8], source: &str) -> Result<Fetched, ProviderError> {
    let bad =
        |what: &str| ProviderError::Request(format!("AWS credentials from the {source}: {what}"));
    let doc: Document = serde_json::from_slice(body)
        .map_err(|_| bad("the response is not a credentials document"))?;
    if doc.code.as_deref().is_some_and(|code| code != "Success") {
        return Err(bad("the response reports a failure"));
    }
    let present = |value: Option<String>| value.filter(|text| !text.is_empty());
    let (Some(access_key), Some(secret)) =
        (present(doc.access_key_id), present(doc.secret_access_key))
    else {
        return Err(bad("the response has no access key pair"));
    };
    let expires_unix = doc
        .expiration
        .as_deref()
        .and_then(unix_from_rfc3339)
        .ok_or_else(|| bad("the response has no readable Expiration"))?;
    Ok(Fetched {
        keys: RemoteKeys {
            access_key,
            secret_key: Secret::new(secret),
            session_token: present(doc.token).map(Secret::new),
        },
        expires_unix,
    })
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}
