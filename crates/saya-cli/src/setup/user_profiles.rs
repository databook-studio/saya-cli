//! The user config's model profiles (`[[ai.endpoints]]`) and phase roles
//! (`[ai.roles]`) a host asks to change: spliced into the file the way the
//! `[ai]` edit is, every other line byte for byte, and checked by the real
//! parser and resolver before anything is offered. Pure: writes nothing.

use super::SetupError;
use super::user_ai::{ProfileChange, UserAiPlan, splice_table};

/// One profile to create or replace, every value already checked and rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Upsert {
    pub(crate) name: String,
    pub(crate) provider: &'static str,
    pub(crate) model: String,
    pub(crate) base_url: Option<String>,
    /// The inline key reference (`{ env = "X" }`), never a key.
    pub(crate) key: Option<String>,
    pub(crate) description: Option<String>,
}

/// What a plan changes about profiles and roles. A role of `None` is removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProfileEdits {
    pub(crate) upsert: Vec<Upsert>,
    pub(crate) remove: Vec<String>,
    pub(crate) roles: Vec<(&'static str, Option<String>)>,
    /// The whole fallback chain; `Some(empty)` clears it.
    pub(crate) fallback: Option<Vec<String>>,
    /// `[ai.review] auto` and `[ai.escalation] when`, already checked.
    pub(crate) review_auto: Option<String>,
    pub(crate) escalation_when: Option<String>,
}

impl ProfileEdits {
    pub(crate) fn is_empty(&self) -> bool {
        self.upsert.is_empty()
            && self.remove.is_empty()
            && self.roles.is_empty()
            && self.fallback.is_none()
            && self.review_auto.is_none()
            && self.escalation_when.is_none()
    }
}

fn quoted(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

fn render(profile: &Upsert, api: Option<&str>) -> String {
    let mut text = format!(
        "[[ai.endpoints]]\nname = {}\nprovider = {}\nmodel = {}\n",
        quoted(&profile.name),
        quoted(profile.provider),
        quoted(&profile.model)
    );
    if let Some(url) = &profile.base_url {
        text.push_str(&format!("base_url = {}\n", quoted(url)));
    }
    if let Some(key) = &profile.key {
        text.push_str(&format!("api_key = {key}\n"));
    }
    if let Some(api) = api {
        text.push_str(&format!("api = {}\n", quoted(api)));
    }
    if let Some(description) = &profile.description {
        text.push_str(&format!("description = {}\n", quoted(description)));
    }
    text
}

/// A `[[ai.endpoints]]` block: its first and one-past-last line.
fn blocks(lines: &[String]) -> Vec<(usize, usize)> {
    let header = |line: &str| {
        let line = line.trim();
        line == "[[ai.endpoints]]"
            || line
                .strip_prefix("[[ai.endpoints]]")
                .is_some_and(|rest| rest.trim_start().starts_with('#'))
    };
    let mut found = Vec::new();
    for (start, line) in lines.iter().enumerate() {
        if header(line) {
            let end = (start + 1..lines.len())
                .find(|&at| lines[at].trim_start().starts_with('['))
                .unwrap_or(lines.len());
            found.push((start, end));
        }
    }
    found
}

fn block_table(lines: &[String], (start, end): (usize, usize)) -> Option<toml::Table> {
    let table: toml::Table = toml::from_str(&lines[start..end].concat()).ok()?;
    table
        .get("ai")?
        .get("endpoints")?
        .as_array()?
        .first()?
        .as_table()
        .cloned()
}

fn name_of(table: &toml::Table) -> Option<&str> {
    table.get("name")?.as_str()
}

fn summary(table: &toml::Table) -> String {
    let text = |key: &str| table.get(key).and_then(toml::Value::as_str).unwrap_or("?");
    format!("{} {}", text("provider"), text("model"))
}

/// Plans `edits` onto the content `plan` already holds, and records each
/// change on it.
pub(crate) fn apply(
    dir: &std::path::Path,
    plan: &mut UserAiPlan,
    edits: &ProfileEdits,
) -> Result<(), SetupError> {
    let refuse = |why: String| SetupError::InvalidResult(why);
    let mut lines: Vec<String> = plan
        .content
        .split_inclusive('\n')
        .map(str::to_owned)
        .collect();
    if let Some(last) = lines.last_mut()
        && !last.ends_with('\n')
    {
        last.push('\n');
    }
    let mut changes = Vec::new();
    for name in &edits.remove {
        let at = blocks(&lines)
            .into_iter()
            .find(|&span| block_table(&lines, span).is_some_and(|t| name_of(&t) == Some(name)));
        let Some((start, end)) = at else { continue };
        let before = block_table(&lines, (start, end)).map(|table| summary(&table));
        lines.drain(start..end);
        changes.push(ProfileChange {
            path: format!("ai.endpoints.{name}"),
            before,
            after: None,
        });
    }
    for profile in &edits.upsert {
        let existing = blocks(&lines).into_iter().find(|&span| {
            block_table(&lines, span).is_some_and(|t| name_of(&t) == Some(&profile.name))
        });
        let before = existing
            .and_then(|span| block_table(&lines, span))
            .map(|t| summary(&t));
        let api = existing
            .and_then(|span| block_table(&lines, span))
            .and_then(|table| {
                table
                    .get("api")
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned)
            });
        // The shown address has no userinfo, query or fragment: sent back
        // unchanged it keeps the stored one rather than shortening it.
        let stored = existing
            .and_then(|span| block_table(&lines, span))
            .and_then(|table| {
                table
                    .get("base_url")
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned)
            });
        let mut profile = profile.clone();
        if let (Some(sent), Some(stored)) = (&profile.base_url, stored)
            && super::shown_base_url(&stored).as_deref() == super::shown_base_url(sent).as_deref()
        {
            profile.base_url = Some(stored);
        }
        let text = render(&profile, api.as_deref());
        match existing {
            Some((start, end)) => {
                lines.splice(start..end, text.split_inclusive('\n').map(str::to_owned));
            }
            None => {
                if !lines.is_empty() {
                    lines.push("\n".to_owned());
                }
                lines.extend(text.split_inclusive('\n').map(str::to_owned));
            }
        }
        let after = Some(format!("{} {}", profile.provider, profile.model));
        changes.push(ProfileChange {
            path: format!("ai.endpoints.{}", profile.name),
            before,
            after,
        });
    }
    let mut content = lines.concat();
    if !edits.roles.is_empty() {
        let before: toml::Table = toml::from_str(&content).map_err(|e| refuse(e.to_string()))?;
        let current = |role: &str| {
            before
                .get("ai")?
                .get("roles")?
                .get(role)?
                .as_str()
                .map(str::to_owned)
        };
        let wanted: Vec<(&str, Option<String>)> = edits
            .roles
            .iter()
            .map(|(role, name)| (*role, name.as_deref().map(quoted)))
            .collect();
        content = splice_table(&content, "ai.roles", &wanted);
        for (role, name) in &edits.roles {
            let before = current(role);
            if before != *name {
                changes.push(ProfileChange {
                    path: format!("ai.roles.{role}"),
                    before,
                    after: name.clone(),
                });
            }
        }
    }
    let (routed, route_changes) = super::user_routes::apply(&content, edits);
    content = routed;
    changes.extend(route_changes);
    still_named(&content, &edits.remove)?;
    super::plan::validate_config_content(
        &content,
        None,
        &super::plan::connections_seen(dir, &[])?,
    )?;
    plan.content = content;
    plan.profile_changes.extend(changes);
    Ok(())
}

/// A removed profile no role may still name: the reason is the role.
fn still_named(content: &str, removed: &[String]) -> Result<(), SetupError> {
    let table: toml::Table = toml::from_str(content).map_err(|error| {
        SetupError::InvalidResult(format!("config.toml could not be edited safely ({error})"))
    })?;
    let Some(roles) = table
        .get("ai")
        .and_then(|ai| ai.get("roles"))
        .and_then(toml::Value::as_table)
    else {
        return Ok(());
    };
    for (role, name) in roles {
        // A role names one profile; `fallback` names a list of them.
        let named: Vec<&str> = match name {
            toml::Value::Array(items) => items.iter().filter_map(toml::Value::as_str).collect(),
            other => other.as_str().into_iter().collect(),
        };
        if let Some(name) = named
            .into_iter()
            .find(|name| removed.iter().any(|gone| gone == name))
        {
            return Err(SetupError::InvalidResult(format!(
                "profile {name:?} is still the {role} role: clear that role in the same plan"
            )));
        }
    }
    Ok(())
}
