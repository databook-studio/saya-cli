//! How a turn that did not answer ended, as the session record keeps it.

use serde::{Deserialize, Serialize};

use crate::redaction::redact;

/// The most changed paths one ending names; the rest are only counted.
pub const ENDING_FILES_MAX: usize = 20;
const ENDING_REASON_MAX_BYTES: usize = 300;
const ENDING_PATH_MAX_BYTES: usize = 200;

/// The way a turn ended short of an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnEndKind {
    /// The user stopped it.
    Cancelled,
    /// A progress guard paused it.
    Paused,
    /// It reached a budget or limit.
    Limit,
    /// Something failed.
    Failed,
}

/// The limit a pause named: its configuration key, its value and what was
/// measured against it, in the key's own unit (micro-USD for a cost).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndingLimit {
    pub key: String,
    pub value: u64,
    pub measured: u64,
}

/// Why a turn has no full answer, and what it changed. The turn's `assistant`
/// holds only the agent's own words; the note a model reads is composed from
/// this and never stored as prose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnEnding {
    pub how: TurnEndKind,
    /// One short line, redacted and bounded; empty when `how` says it all.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// The paths the turn changed, when they are known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The class of the guard that paused it, when one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<String>,
    /// The limit it paused on, when it named one. Additive and absent
    /// otherwise: a version that does not know it reads the record without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<EndingLimit>,
    /// How many further changed paths are not named.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more_files: u32,
}

impl TurnEnding {
    pub fn new(how: TurnEndKind, reason: &str) -> Self {
        let mut ending = Self {
            how,
            reason: reason.to_owned(),
            guard: None,
            limit: None,
            files: Vec::new(),
            more_files: 0,
        };
        ending.prepare();
        ending
    }

    /// The same ending naming `files`.
    pub fn with_files(mut self, files: Vec<String>) -> Self {
        self.files = files;
        self.prepare();
        self
    }

    /// Redacts and bounds every text in place.
    pub fn prepare(&mut self) {
        let line = self.reason.lines().next().unwrap_or_default().trim();
        self.reason = clip(redact(line), ENDING_REASON_MAX_BYTES);
        let dropped = self.files.len().saturating_sub(ENDING_FILES_MAX);
        self.files.truncate(ENDING_FILES_MAX);
        self.more_files = self
            .more_files
            .saturating_add(u32::try_from(dropped).unwrap_or(u32::MAX));
        if let Some(limit) = &mut self.limit {
            limit.key = clip(redact(&limit.key), ENDING_PATH_MAX_BYTES);
        }
        for file in &mut self.files {
            *file = clip(redact(file), ENDING_PATH_MAX_BYTES);
        }
    }
}

fn clip(mut text: String, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a version without the field does with it, and the other way round.
    #[test]
    fn an_ending_with_and_without_a_limit_is_read_by_either_version() {
        let mut ending = TurnEnding::new(TurnEndKind::Paused, "a limit");
        let without = serde_json::to_value(&ending).unwrap();
        assert!(without.get("limit").is_none());
        assert_eq!(
            serde_json::from_value::<TurnEnding>(without).unwrap(),
            ending
        );
        ending.limit = Some(EndingLimit {
            key: "limits.day_cost_usd".into(),
            value: 5,
            measured: 6,
        });
        let mut later = serde_json::to_value(&ending).unwrap();
        later["not_known_yet"] = true.into();
        assert_eq!(serde_json::from_value::<TurnEnding>(later).unwrap(), ending);
    }
}
