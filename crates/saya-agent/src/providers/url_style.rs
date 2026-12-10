//! How a request URL is built from `base_url`, the model and an API suffix.
//!
//! `Default` is the shape every existing route uses: `{base}/{suffix}`. A
//! cloud route that addresses a deployment instead of a model names its own
//! style. The suffix stays a parameter so a second API on the same route (the
//! Responses API) reuses the style.

use crate::ProviderError;

/// The URL shape of one route.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum UrlStyle {
    /// `{base}/{suffix}`, falling back to the provider's own default base.
    #[default]
    Default,
    /// Azure OpenAI. `base_url` is the resource root and the model is the
    /// deployment name. With an `api_version` the URL is
    /// `{root}/openai/deployments/{deployment}/{suffix}?api-version={version}`;
    /// without one it is the versionless `{root}/openai/v1/{suffix}`.
    Azure { api_version: Option<String> },
    /// Google Vertex AI. The model sits in the URL path under its publisher.
    Vertex {
        project: String,
        location: String,
        publisher: VertexPublisher,
    },
}

/// Who publishes the model on Vertex AI: the URL path and the wire differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexPublisher {
    Google,
    Anthropic,
}

/// The scheme and host a Vertex AI call goes to: a stated base replaces only
/// the host, `global` has no location prefix, and any other location prefixes it.
/// The one place the host is decided, so `saya config doctor` names the host the
/// provider really uses.
pub fn vertex_host(base: Option<&str>, location: &str) -> String {
    match base.map(|base| base.trim().trim_end_matches('/')) {
        Some(base) if !base.is_empty() => base.to_owned(),
        _ if location == "global" => "https://aiplatform.googleapis.com".to_owned(),
        _ => format!(
            "https://{}-aiplatform.googleapis.com",
            encode_component(location)
        ),
    }
}

impl UrlStyle {
    pub(super) fn endpoint(
        &self,
        base: Option<&str>,
        default: &str,
        model: &str,
        suffix: &str,
    ) -> String {
        match self {
            Self::Default | Self::Vertex { .. } => super::settings::endpoint(base, default, suffix),
            Self::Azure { api_version } => {
                let root = base.unwrap_or_default().trim_end_matches('/');
                match api_version {
                    Some(version) => format!(
                        "{root}/openai/deployments/{}/{suffix}?api-version={}",
                        encode_component(model),
                        encode_component(version)
                    ),
                    None => format!("{root}/openai/v1/{suffix}"),
                }
            }
        }
    }

    /// The URL of a model-addressed call (`{verb}` is the API method, for
    /// example `generateContent`), for the styles that put the model in the
    /// path. `None` for a style whose route builds its own URL. A stated base
    /// replaces only the host, so a private endpoint or a loopback fake works.
    pub(super) fn model_endpoint(
        &self,
        base: Option<&str>,
        model: &str,
        verb: &str,
    ) -> Option<String> {
        let Self::Vertex {
            project,
            location,
            publisher,
        } = self
        else {
            return None;
        };
        let host = vertex_host(base, location);
        Some(format!(
            "{host}/v1/projects/{}/locations/{}/publishers/{}/models/{}:{verb}",
            encode_component(project),
            encode_component(location),
            publisher.as_str(),
            // `@` is a valid path character and a Claude version separator.
            encode_component(model).replace("%40", "@"),
        ))
    }

    /// A style that cannot guess a base refuses to start without one.
    pub(super) fn validate(&self, base: Option<&str>) -> Result<(), ProviderError> {
        match self {
            Self::Vertex {
                project, location, ..
            } if project.trim().is_empty() || location.trim().is_empty() => {
                Err(ProviderError::configuration(
                    "a Vertex AI route needs ai.cloud.project and ai.cloud.location",
                ))
            }
            Self::Azure { .. } if base.is_none_or(|base| base.trim().is_empty()) => {
                Err(ProviderError::configuration(
                    "an Azure OpenAI route needs [ai] base_url, the resource root",
                ))
            }
            _ => Ok(()),
        }
    }
}

impl VertexPublisher {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Anthropic => "anthropic",
        }
    }
}

/// Percent-encodes everything but the RFC 3986 unreserved characters, so a
/// value can sit in one path segment or one query value.
pub(super) fn encode_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
#[path = "url_style_tests.rs"]
mod tests;
