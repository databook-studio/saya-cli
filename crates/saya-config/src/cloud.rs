//! `[ai.cloud]`: the settings a cloud-hosted model route needs beyond a base
//! URL and a key.
//!
//! Scalars (a region, a tenant id, an API version) are plain strings. Every
//! secret is a *reference* (`{ env = ... }`, `{ file = ... }`,
//! `{ keyring = ... }`) that is resolved only when the provider is built and
//! never stored in the resolved settings. Every string is bounded like the
//! endpoint strings, because each one ends up in a URL or a header.

use saya_types::SecretRef;
use serde::Deserialize;

use crate::{
    ConfigError,
    endpoints::MAX_ENDPOINT_STRING_CHARS,
    provenance::{Recorder, SettingSource},
};

/// How a request to the cloud route authenticates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CloudAuth {
    /// A static API key from `[ai] api_key`.
    Key,
    /// A Microsoft Entra ID bearer token.
    Entra,
    /// AWS credentials.
    Aws,
    /// Google application default credentials.
    Adc,
}

impl CloudAuth {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Key => "key",
            Self::Entra => "entra",
            Self::Aws => "aws",
            Self::Adc => "adc",
        }
    }
}

/// The cloud a preset routes through; `None` on a preset that is a plain
/// HTTPS API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudRoute {
    /// Azure OpenAI deployments.
    Azure,
    /// Google Vertex AI: Gemini and Claude models in a project and location.
    Vertex,
}

/// The `[ai.cloud]` table as written.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloudFile {
    pub region: Option<String>,
    pub profile: Option<String>,
    pub project: Option<String>,
    pub location: Option<String>,
    /// The API version query value; absent selects the versionless surface.
    pub api_version: Option<String>,
    pub auth: Option<CloudAuth>,
    /// A ready credential (for example an access token) as a reference.
    pub credentials: Option<SecretRef>,
    pub tenant_id: Option<String>,
    pub client_id: Option<String>,
    /// The client secret, as a reference.
    pub client_secret: Option<SecretRef>,
    /// The token authority; `https`, or `http` only to a loopback address.
    pub authority_host: Option<String>,
    /// The token scope, for clouds whose resource host differs.
    pub scope: Option<String>,
}

/// `[ai.cloud]` after validation. Secrets stay references.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResolvedCloud {
    pub region: Option<String>,
    pub profile: Option<String>,
    pub project: Option<String>,
    pub location: Option<String>,
    pub api_version: Option<String>,
    /// The stated mode, `key` when none was.
    pub auth: Option<CloudAuth>,
    pub credentials: Option<SecretRef>,
    pub tenant_id: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<SecretRef>,
    pub authority_host: Option<String>,
    pub scope: Option<String>,
}

impl CloudFile {
    /// Overlays the fields `layer` states; an unstated field keeps its value.
    pub(crate) fn merge(&mut self, layer: &Self, recorder: &mut Recorder, source: &SettingSource) {
        macro_rules! overlay {
            ($($field:ident),+) => {$(
                if layer.$field.is_some() {
                    self.$field = layer.$field.clone();
                    recorder.record(concat!("ai.cloud.", stringify!($field)), source.clone());
                }
            )+};
        }
        overlay!(
            region,
            profile,
            project,
            location,
            api_version,
            auth,
            tenant_id,
            client_id
        );
        overlay!(authority_host, scope);
        if let Some(secret) = layer.credentials.as_ref() {
            self.credentials = Some(secret.clone());
            recorder.record_secret("ai.cloud.credentials", source.clone(), secret);
        }
        if let Some(secret) = layer.client_secret.as_ref() {
            self.client_secret = Some(secret.clone());
            recorder.record_secret("ai.cloud.client_secret", source.clone(), secret);
        }
    }
}

#[path = "cloud/resolve.rs"]
mod resolution;
#[path = "cloud/route.rs"]
mod route;

pub(crate) use resolution::resolve;

/// The stated fields of a resolved `[ai.cloud]` for diagnostics: scalars as
/// written, each credential as its redacted label, never a value.
pub(crate) fn diagnostics(
    cloud: &ResolvedCloud,
) -> std::collections::BTreeMap<&'static str, String> {
    let mut out = std::collections::BTreeMap::new();
    for (key, value) in [
        ("region", &cloud.region),
        ("profile", &cloud.profile),
        ("project", &cloud.project),
        ("location", &cloud.location),
        ("api_version", &cloud.api_version),
        ("tenant_id", &cloud.tenant_id),
        ("client_id", &cloud.client_id),
        ("authority_host", &cloud.authority_host),
        ("scope", &cloud.scope),
    ] {
        if let Some(value) = value {
            out.insert(key, value.clone());
        }
    }
    if let Some(auth) = cloud.auth {
        out.insert("auth", auth.as_str().to_owned());
    }
    for (key, reference) in [
        ("credentials", &cloud.credentials),
        ("client_secret", &cloud.client_secret),
    ] {
        if let Some(reference) = reference {
            out.insert(key, reference.redacted_label());
        }
    }
    out
}
