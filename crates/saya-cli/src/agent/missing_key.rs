//! The words for a provider whose API key cannot be had: the cause, and the
//! one thing to do about it, never the key itself.
//!
//! A state change (`/provider`, `/model`) is checked with this before the run
//! is rebuilt, so a missing key is one line a person acts on instead of the
//! provider layer's generic "API key unavailable".

use saya_config::{ConfigError, ResolvedAi, SecretRef, SecretResolver};

/// Why `ai`'s API key cannot be resolved, as one line; `None` when the key
/// resolves or the provider states none (a local model needs no key).
pub(crate) fn unavailable(ai: &ResolvedAi, resolver: &dyn SecretResolver) -> Option<String> {
    let reference = ai.api_key.as_ref()?;
    let error = resolver.resolve(reference).err()?;
    let name = ai.preset.unwrap_or(ai.provider.as_str());
    Some(match (error, reference) {
        (ConfigError::MissingSecret(_), SecretRef::Env { env }) => {
            format!("no API key for {name}: set {env} (or saya config key set {name})")
        }
        (ConfigError::MissingSecret(_), SecretRef::Keyring { keyring }) => {
            format!(
                "no API key for {name}: the key store has no entry {keyring} (saya config key set {keyring})"
            )
        }
        (ConfigError::MissingSecret(_), _) => {
            format!("no API key for {name}: its key file is missing or empty")
        }
        (other, _) => format!("the API key for {name} could not be read: {other}"),
    })
}

#[cfg(test)]
#[path = "missing_key_tests.rs"]
mod tests;
