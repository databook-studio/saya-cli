//! The value of a `provider` setting: a wire protocol, optionally reached
//! through a named preset.
//!
//! This is the one place a preset name is mapped to settings. Everything past
//! resolution sees only the protocol ([`AiProvider`]) plus the preset's name
//! for diagnostics.

use saya_types::SecretRef;
use serde::{Deserialize, Deserializer, de};

use crate::{AiProvider, ConfigError, ProviderPreset, preset};

/// A parsed `provider` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderName {
    protocol: AiProvider,
    preset: Option<&'static ProviderPreset>,
}

impl From<AiProvider> for ProviderName {
    fn from(protocol: AiProvider) -> Self {
        Self {
            protocol,
            preset: None,
        }
    }
}

impl ProviderName {
    /// The wire protocol requests are sent with.
    pub const fn protocol(self) -> AiProvider {
        self.protocol
    }

    /// The preset the name selected, `None` for a plain protocol name.
    pub const fn preset(self) -> Option<&'static ProviderPreset> {
        self.preset
    }

    /// The name as written in config.
    pub const fn as_str(self) -> &'static str {
        match self.preset {
            Some(row) => row.name,
            None => self.protocol.as_str(),
        }
    }

    /// Parses a protocol name or a preset name. The protocol names are
    /// tried first, so they keep their exact earlier meaning.
    pub fn parse(value: &str) -> Option<Self> {
        match AiProvider::parse(value) {
            Some(protocol) => Some(protocol.into()),
            None => preset(value).map(|row| Self {
                protocol: row.protocol,
                preset: Some(row),
            }),
        }
    }

    /// The preset's default model, `None` for a plain protocol name.
    pub(crate) fn preset_model(self) -> Option<&'static str> {
        self.preset.map(|row| row.model)
    }

    /// The preset's default base URL, `None` for a plain protocol name.
    pub(crate) fn preset_base_url(self) -> Option<&'static str> {
        self.preset
            .map(|row| row.base_url)
            .filter(|url| !url.is_empty())
    }

    /// The preset's conventional key reference, `None` for a plain protocol name.
    pub(crate) fn preset_api_key(self) -> Option<SecretRef> {
        self.preset.map(|row| SecretRef::Env {
            env: row.key_env.to_owned(),
        })
    }

    /// Like [`ProviderName::parse`], with a typed error listing the accepted names.
    pub fn parse_checked(value: &str) -> Result<Self, ConfigError> {
        Self::parse(value).ok_or_else(|| ConfigError::UnknownProvider {
            name: value.chars().take(64).collect(),
            accepted: accepted_names(),
        })
    }
}

/// Every accepted `provider` spelling, comma separated.
pub fn accepted_names() -> String {
    let mut names: Vec<&str> = vec![
        AiProvider::Ollama.as_str(),
        AiProvider::OpenaiCompatible.as_str(),
        AiProvider::Openai.as_str(),
        AiProvider::Anthropic.as_str(),
        AiProvider::Gemini.as_str(),
        AiProvider::Bedrock.as_str(),
    ];
    names.extend(crate::PRESETS.iter().map(|row| row.name));
    names.sort_unstable();
    names.dedup();
    names.join(", ")
}

/// The first `provider` in raw config text that is neither a protocol nor a
/// preset, as the typed error that lists the accepted names. Serde's own
/// message is deliberately value-free, so the text is read directly, the way a
/// retired key is named.
pub(crate) fn unknown_provider_in(raw: &str) -> Option<ConfigError> {
    let value: toml::Value = toml::from_str(raw).ok()?;
    let ai = value.get("ai")?;
    let endpoints = ai.get("endpoints").and_then(toml::Value::as_array);
    std::iter::once(ai)
        .chain(endpoints.into_iter().flatten())
        .filter_map(|table| table.get("provider")?.as_str())
        .find_map(|name| ProviderName::parse_checked(name).err())
}

impl<'de> Deserialize<'de> for ProviderName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::parse_checked(&value).map_err(de::Error::custom)
    }
}
