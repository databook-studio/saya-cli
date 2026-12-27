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

/// A profile or role the plan sets (`after`) or removes (`after: None`):
/// `ai.endpoints.<name>` or `ai.roles.<role>`, the value as a host may see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProfileChange {
    pub(crate) path: String,
    pub(crate) before: Option<String>,
    pub(crate) after: Option<String>,
}

/// The planned change to the user's `spending.toml`, when there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpendingPlan {
    pub(crate) changes: Vec<ProfileChange>,
    pub(crate) content: String,
    /// The bytes the plan was made against (`None`: no file yet).
    pub(crate) snapshot: Option<Vec<u8>>,
}

/// The planned change to the user's `config.toml`, and to the spending file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UserAiPlan {
    pub(crate) created: bool,
    pub(crate) changes: Vec<AiChange>,
    /// The profiles and roles the plan changes (`user_profiles`).
    pub(crate) profile_changes: Vec<ProfileChange>,
    pub(crate) content: String,
    /// The bytes the plan was made against (`None`: no file yet).
    pub(crate) snapshot: Option<Vec<u8>>,
    pub(crate) spending: Option<SpendingPlan>,
}

impl UserAiPlan {
    fn changes_config(&self) -> bool {
        !self.changes.is_empty() || !self.profile_changes.is_empty()
    }

    fn changed_spending(&self) -> Option<&SpendingPlan> {
        self.spending
            .as_ref()
            .filter(|plan| !plan.changes.is_empty())
    }

    /// The engine plan to commit: no write at all when nothing changes.
    pub(crate) fn setup_plan(&self) -> SetupPlan {
        let config = self.changes_config().then(|| PlannedWrite {
            file: super::CONFIG_FILE.into(),
            created: self.created,
            content: self.content.clone(),
        });
        let spending = self.changed_spending().map(|plan| PlannedWrite {
            file: super::SPENDING_FILE.into(),
            created: plan.snapshot.is_none(),
            content: plan.content.clone(),
        });
        SetupPlan {
            writes: config.into_iter().chain(spending).collect(),
            notes: Vec::new(),
        }
    }

    /// What each file the plan writes must still hold for it to be applied.
    pub(crate) fn expected(&self) -> Vec<(&'static str, Option<&[u8]>)> {
        let config = self
            .changes_config()
            .then_some((CONFIG_FILE, self.snapshot.as_deref()));
        let spending = self.changed_spending();
        let spending = spending.map(|plan| (super::SPENDING_FILE, plan.snapshot.as_deref()));
        config.into_iter().chain(spending).collect()
    }

    /// The file the plan is about, and whether it makes it: the spending file
    /// when nothing else changes.
    pub(crate) fn main_file(&self) -> (&'static str, bool) {
        match self.changed_spending() {
            Some(plan) if !self.changes_config() => (super::SPENDING_FILE, plan.snapshot.is_none()),
            _ => (CONFIG_FILE, self.created),
        }
    }
}

/// The `[ai]` keys a draft owns, in the order they are listed.
const KEYS: [&str; 4] = ["provider", "model", "base_url", "api_key"];

/// One key of `[ai]` (or `[ai.cloud]`, for a `cloud.` key) a plan sets:
/// the TOML text to write and the text to show, `None` to remove the key.
pub(crate) type Wanted = (&'static str, Option<String>, Option<String>);

/// Plans the edits against the user's `config.toml` in `dir`: the key-level
/// change, and the file's content with only those keys edited. Every other
/// line stays byte for byte. A file the edit cannot change with certainty
/// (the table spelled inline, a duplicate key) is refused, never guessed at.
/// `draft` is checked when the provider changes.
pub(crate) fn plan_edits(
    dir: &Path,
    draft: Option<&ProviderDraft>,
    wanted: Vec<Wanted>,
) -> Result<UserAiPlan, SetupError> {
    super::draft::SetupDraft {
        provider: draft.cloned(),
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
    let mut changes = Vec::new();
    let mut edits = Vec::new();
    for (key, raw, shown) in &wanted {
        let before = found(&table, key);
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
    verify(dir, &content, draft, &wanted)?;
    Ok(UserAiPlan {
        created: snapshot.is_none(),
        changes,
        profile_changes: Vec::new(),
        content,
        snapshot,
        spending: None,
    })
}

/// The value a key has in the file, as a host may be shown it.
fn found(table: &toml::Table, key: &str) -> Option<String> {
    let ai = table.get("ai")?;
    match key.strip_prefix("cloud.") {
        Some(inner) => ai.get("cloud")?.get(inner),
        None => ai.get(key),
    }
    .map(display)
}

/// Each key with the TOML text to write and the text to show, `None` for a
/// key the draft does not set (an old value of it is removed).
pub(crate) fn wanted(draft: &ProviderDraft) -> Vec<Wanted> {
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
    let mut rows = vec![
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
    ];
    if let Some(cloud) = &draft.cloud {
        rows.extend(super::cloud_route::wanted(cloud));
    }
    rows
}

/// A value as a host may be shown it: strings as themselves, a key reference
/// as its name, and a file reference without the path.
fn display(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        toml::Value::Boolean(flag) => flag.to_string(),
        toml::Value::Integer(number) => number.to_string(),
        toml::Value::Float(number) => number.to_string(),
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

fn is_header(line: &str, table: &str) -> bool {
    let header = format!("[{table}]");
    let line = line.trim();
    line == header
        || line
            .strip_prefix(header.as_str())
            .is_some_and(|rest| rest.trim_start().starts_with('#'))
}

fn assigns(line: &str, key: &str) -> bool {
    line.trim_start()
        .strip_prefix(key)
        .is_some_and(|rest| rest.trim_start().starts_with('='))
}

/// `existing` with each edit set (or removed, for `None`) inside `[ai]` or,
/// for a `cloud.` key, `[ai.cloud]`; a table is appended when the file has
/// none and a value is to be set.
fn splice(existing: &str, edits: &[(&str, Option<String>)]) -> String {
    let (cloud, ai): (Vec<_>, Vec<_>) = edits
        .iter()
        .cloned()
        .partition(|(key, _)| key.starts_with("cloud."));
    let cloud: Vec<_> = cloud
        .into_iter()
        .map(|(key, value)| (key.trim_start_matches("cloud."), value))
        .collect();
    let content = splice_table(existing, "ai", &ai);
    splice_table(&content, "ai.cloud", &cloud)
}

pub(super) fn splice_table(
    existing: &str,
    table: &str,
    edits: &[(&str, Option<String>)],
) -> String {
    if edits.is_empty() {
        return existing.to_owned();
    }
    let mut lines: Vec<String> = existing.split_inclusive('\n').map(str::to_owned).collect();
    if let Some(last) = lines.last_mut()
        && !last.ends_with('\n')
    {
        last.push('\n');
    }
    let Some(header) = lines.iter().position(|line| is_header(line, table)) else {
        if edits.iter().all(|(_, value)| value.is_none()) {
            return lines.concat();
        }
        if !lines.is_empty() {
            lines.push("\n".to_owned());
        }
        lines.push(format!("[{table}]\n"));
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
    dir: &Path,
    content: &str,
    draft: Option<&ProviderDraft>,
    wanted: &[Wanted],
) -> Result<(), SetupError> {
    let unsafe_edit = |why: String| {
        SetupError::InvalidResult(format!(
            "config.toml could not be edited safely ({why}); edit its [ai] table by hand"
        ))
    };
    let table: toml::Table =
        toml::from_str(content).map_err(|error| unsafe_edit(error.to_string()))?;
    for (key, _, shown) in wanted {
        if found(&table, key) != *shown {
            return Err(unsafe_edit(format!("{key} did not take")));
        }
    }
    super::plan::validate_config_content(content, draft, &super::plan::connections_seen(dir, &[])?)
}
