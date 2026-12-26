//! The person's `spending.toml` as this process reads it.
//!
//! Every configuration that names the same file shares one reading, so a chat
//! that opens while the file is broken has the limits the others still have.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use saya_config::SpendingSettings;

use super::policy::{Stamp, stamp};

/// Why the file is not followed as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SettingsProblem {
    /// It cannot be read, or states something that is no amount. `held` says
    /// whether what it stated before stays in force; with nothing before it, no
    /// limit is known, and what costs money does not start.
    Unread { why: String, held: bool },
    /// It has settings this version does not know.
    Unknown(Vec<String>),
}

impl SettingsProblem {
    /// Whether the limits are not known at all. To go on would be to take an
    /// unreadable limit for none, and money that is spent does not come back; a
    /// request that waits does.
    pub(crate) fn blocks(&self) -> bool {
        matches!(self, Self::Unread { held: false, .. })
    }
}

/// What is in force, and what is wrong with the file.
#[derive(Debug, Clone, Default)]
pub(crate) struct Settings {
    pub(crate) stated: Arc<SpendingSettings>,
    pub(crate) problem: Option<SettingsProblem>,
}

#[derive(Default)]
struct Kept {
    /// The file as it was when it was last read well; `Some(None)` is no file.
    seen: Option<Option<Stamp>>,
    good: Option<Arc<SpendingSettings>>,
    problem: Option<SettingsProblem>,
}

static KEPT: Mutex<BTreeMap<PathBuf, Kept>> = Mutex::new(BTreeMap::new());

/// The settings of the file at `path`, read again when it changed. No file is
/// no limit and no price.
pub(crate) fn read(path: &Path) -> Settings {
    let mut files = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let kept = files.entry(path.to_owned()).or_default();
    // Noted before the file is read: a change made meanwhile is seen as one.
    let now = stamp(path);
    if kept.seen.is_none() || kept.seen != Some(now.clone()) {
        match load(path) {
            Ok(stated) => {
                kept.problem = (!stated.unknown.is_empty())
                    .then(|| SettingsProblem::Unknown(stated.unknown.clone()));
                kept.good = Some(Arc::new(stated));
                kept.seen = Some(now);
            }
            Err(why) => {
                let held = kept.good.is_some();
                kept.problem = Some(SettingsProblem::Unread { why, held });
                // It is read again with the next question.
                kept.seen = None;
            }
        }
    }
    Settings {
        stated: kept.good.clone().unwrap_or_default(),
        problem: kept.problem.clone(),
    }
}

/// What the file in the user's configuration folder states.
pub(crate) fn in_home(home: &Path) -> SpendingSettings {
    let read = read(&home.join(saya_config::SPENDING_FILE));
    read.stated.as_ref().clone()
}

fn load(path: &Path) -> Result<SpendingSettings, String> {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(SpendingSettings::default()),
        _ => {}
    }
    let text = crate::config::sources::read_config_text(path).map_err(|error| error.to_string())?;
    SpendingSettings::from_toml(&text).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
