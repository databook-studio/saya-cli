//! `package.toml`: what a package says about itself. The reader is strict — a
//! key it does not know is a refusal, because a manifest that grows a setting
//! (a hook, a server, a profile) must never be half understood.

use serde::Deserialize;

use crate::plugins::skills::is_safe_name;

/// Longest description, in bytes.
const MAX_DESCRIPTION: usize = 200;
/// Longest version string, in bytes.
const MAX_VERSION: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) description: String,
    /// The oldest Saya that may load this package.
    #[serde(default)]
    pub(crate) saya_min: Option<String>,
}

impl Manifest {
    /// Reads and checks a manifest; `Err` is the reason it is refused.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let manifest: Self = toml::from_str(text).map_err(|error| {
            // The first line only: a parser's excerpt can echo the file.
            error
                .message()
                .lines()
                .next()
                .unwrap_or("invalid")
                .to_owned()
        })?;
        manifest.check()?;
        Ok(manifest)
    }

    fn check(&self) -> Result<(), String> {
        if !is_safe_name(&self.name) {
            return Err(
                "`name` uses lowercase letters, digits, and `-`, at most 64 characters".into(),
            );
        }
        if !is_version(&self.version) {
            return Err(format!(
                "`version` is dotted numbers with an optional `-suffix`, at most {MAX_VERSION} bytes"
            ));
        }
        if self.description.is_empty()
            || self.description.len() > MAX_DESCRIPTION
            || self.description.chars().any(char::is_control)
        {
            return Err(format!(
                "`description` is one line of 1 to {MAX_DESCRIPTION} bytes"
            ));
        }
        if let Some(minimum) = &self.saya_min
            && numbers(minimum).is_none()
        {
            return Err("`saya_min` is a dotted version such as `0.5.7`".into());
        }
        Ok(())
    }

    /// Whether `current` is older than `saya_min`.
    pub(crate) fn needs_newer_than(&self, current: &str) -> bool {
        let Some(minimum) = self.saya_min.as_deref().and_then(numbers) else {
            return false;
        };
        numbers(current).is_some_and(|have| have < minimum)
    }
}

/// `1.2.3` or `1.2.3-rc1`: dotted numbers, an optional suffix after `-`.
fn is_version(text: &str) -> bool {
    text.len() <= MAX_VERSION
        && numbers(text).is_some()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

/// The leading dotted numbers of a version, up to a `-` or `+` suffix.
fn numbers(text: &str) -> Option<Vec<u64>> {
    let core = text.split(['-', '+']).next()?;
    let parts: Option<Vec<u64>> = core.split('.').map(|part| part.parse().ok()).collect();
    parts.filter(|parts| (1..=4).contains(&parts.len()))
}
