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
            Self::Default => super::settings::endpoint(base, default, suffix),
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

    /// A style that cannot guess a base refuses to start without one.
    pub(super) fn validate(&self, base: Option<&str>) -> Result<(), ProviderError> {
        match self {
            Self::Azure { .. } if base.is_none_or(|base| base.trim().is_empty()) => {
                Err(ProviderError::configuration(
                    "an Azure OpenAI route needs [ai] base_url, the resource root",
                ))
            }
            _ => Ok(()),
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
