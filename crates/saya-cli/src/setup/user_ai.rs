//! The user config's `[ai]` change a host asks for: the same draft the
//! interactive flow collects, planned against an existing `config.toml`
//! instead of only a missing one. Pure: reads the file (bounded, never a
//! symlink), computes the exact key-level change and the resulting content;
//! writes nothing. [`super::commit_expecting`] publishes it.

use std::path::Path;

use super::draft::ProviderDraft;
use super::plan::{PlannedWrite, SetupPlan};
use super::{CONFIG_FILE, MAX_FILE_BYTES, SetupError, atomic};

/// One `[ai]` key the plan sets (`after`) or removes (`after: None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AiChange {
    pub(crate) key: &'static str,
    pub(crate) before: Option<String>,
    pub(crate) after: Option<String>,
}

/// The planned change to the user's `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UserAiPlan {
    pub(crate) created: bool,
    pub(crate) changes: Vec<AiChange>,
    pub(crate) content: String,
    /// The bytes the plan was made against (`None`: no file yet).
    pub(crate) snapshot: Option<Vec<u8>>,
}

impl UserAiPlan {
    /// The engine plan to commit: no write at all when nothing changes.
    pub(crate) fn setup_plan(&self) -> SetupPlan {
        let writes = if self.changes.is_empty() {
            Vec::new()
        } else {
            vec![PlannedWrite {
                file: super::CONFIG_FILE.into(),
                created: self.created,
                content: self.content.clone(),
            }]
        };
        SetupPlan {
            writes,
            notes: Vec::new(),
        }
    }
}

/// The `[ai]` keys a draft owns, in the order they are listed.
const KEYS: [&str; 4] = ["provider", "model", "base_url", "api_key"];

/// Plans `draft` against the user's `config.toml` in `dir`: the key-level
/// change, and the file's content with only those keys edited. Every other
/// line stays byte for byte. A file the edit cannot change with certainty
/// (the table spelled inline, a duplicate key) is refused, never guessed at.
pub(crate) fn plan_user_ai(dir: &Path, draft: &ProviderDraft) -> Result<UserAiPlan, SetupError> {
    super::draft::SetupDraft {
        provider: Some(draft.clone()),
        profile: None,
    }
    .validate()?;
    let path = dir.join(CONFIG_FILE);
    let snapshot = atomic::read_optional_bounded(&path, MAX_FILE_BYTES)?;
    let existing = match &snapshot {
        Some(bytes) => String::from_utf8(bytes.clone())
            .map_err(|_| SetupError::Existing(format!("{} is not valid UTF-8", path.display())))?,
        None => String::new(),
    };
    let table: toml::Table = toml::from_str(&existing).map_err(|error| {
        SetupError::Existing(format!("{} does not parse: {error}", path.display()))
    })?;
    let wanted = wanted(draft);
    let mut changes = Vec::new();
    let mut edits = Vec::new();
    for (key, raw, shown) in &wanted {
        let before = table.get("ai").and_then(|ai| ai.get(*key)).map(display);
        if before != *shown {
            changes.push(AiChange {
                key,
                before,
                after: shown.clone(),
            });
            edits.push((*key, raw.clone()));
        }
    }
    let content = if edits.is_empty() {
        existing
    } else {
        splice(&existing, &edits)
    };
    verify(&content, draft, &wanted)?;
    Ok(UserAiPlan {
        created: snapshot.is_none(),
        changes,
        content,
        snapshot,
    })
}

/// Each key with the TOML text to write and the text to show, `None` for a
/// key the draft does not set (an old value of it is removed).
fn wanted(draft: &ProviderDraft) -> Vec<(&'static str, Option<String>, Option<String>)> {
    let string = |text: &str| toml::Value::String(text.to_owned()).to_string();
    let reference = draft
        .api_key_env
        .as_ref()
        .map(|env| format!("{{ env = \"{env}\" }}"))
        .or_else(|| {
            draft
                .api_key_keyring
                .as_ref()
                .map(|name| format!("{{ keyring = \"{name}\" }}"))
        });
    vec![
        (
            KEYS[0],
            Some(string(draft.provider.as_str())),
            Some(draft.provider.as_str().to_owned()),
        ),
        (
            KEYS[1],
            Some(string(&draft.model)),
            Some(draft.model.clone()),
        ),
        (
            KEYS[2],
            draft.base_url.as_deref().map(string),
            draft.base_url.clone(),
        ),
        (KEYS[3], reference.clone(), reference),
    ]
}

/// A value as a host may be shown it: strings as themselves, a key reference
/// as its name, and a file reference without the path.
fn display(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        toml::Value::Table(table) => {
            match (table.get("env"), table.get("keyring"), table.get("file")) {
                (Some(toml::Value::String(env)), ..) => format!("{{ env = \"{env}\" }}"),
                (_, Some(toml::Value::String(name)), _) => format!("{{ keyring = \"{name}\" }}"),
                (.., Some(_)) => "{ file = \"[redacted path]\" }".to_owned(),
                _ => "[unrecognised]".to_owned(),
            }
        }
        _ => "[unrecognised]".to_owned(),
    }
}

fn is_ai_header(line: &str) -> bool {
    let line = line.trim();
    line == "[ai]"
        || line
            .strip_prefix("[ai]")
            .is_some_and(|rest| rest.trim_start().starts_with('#'))
}

fn assigns(line: &str, key: &str) -> bool {
    line.trim_start()
        .strip_prefix(key)
        .is_some_and(|rest| rest.trim_start().starts_with('='))
}

/// `existing` with each `(key, value)` set (or removed, for `None`) inside
/// `[ai]`, which is appended when the file has none.
fn splice(existing: &str, edits: &[(&str, Option<String>)]) -> String {
    let mut lines: Vec<String> = existing.split_inclusive('\n').map(str::to_owned).collect();
    if let Some(last) = lines.last_mut()
        && !last.ends_with('\n')
    {
        last.push('\n');
    }
    let Some(header) = lines.iter().position(|line| is_ai_header(line)) else {
        if !lines.is_empty() {
            lines.push("\n".to_owned());
        }
        lines.push("[ai]\n".to_owned());
        for (key, value) in edits {
            if let Some(value) = value {
                lines.push(format!("{key} = {value}\n"));
            }
        }
        return lines.concat();
    };
    for (key, value) in edits {
        let end = (header + 1..lines.len())
            .find(|&at| lines[at].trim_start().starts_with('['))
            .unwrap_or(lines.len());
        let found = (header + 1..end).find(|&at| assigns(&lines[at], key));
        match (found, value) {
            (Some(at), Some(value)) => lines[at] = format!("{key} = {value}\n"),
            (Some(at), None) => {
                lines.remove(at);
            }
            (None, Some(value)) => lines.insert(header + 1, format!("{key} = {value}\n")),
            (None, None) => {}
        }
    }
    lines.concat()
}

/// The edited content must say exactly what was asked, and still be a config
/// the real parser and resolver accept; otherwise the edit was not safe.
fn verify(
    content: &str,
    draft: &ProviderDraft,
    wanted: &[(&'static str, Option<String>, Option<String>)],
) -> Result<(), SetupError> {
    let unsafe_edit = |why: String| {
        SetupError::InvalidResult(format!(
            "config.toml could not be edited safely ({why}); edit its [ai] table by hand"
        ))
    };
    let table: toml::Table =
        toml::from_str(content).map_err(|error| unsafe_edit(error.to_string()))?;
    for (key, _, shown) in wanted {
        let found = table.get("ai").and_then(|ai| ai.get(*key)).map(display);
        if found != *shown {
            return Err(unsafe_edit(format!("{key} did not take")));
        }
    }
    super::plan::validate_config_content(content, Some(draft))
}
