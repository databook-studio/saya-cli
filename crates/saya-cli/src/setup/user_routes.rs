//! The user config's fallback chain (`[ai.roles] fallback`) and the two
//! settings that say when review and escalation run (`[ai.review] auto`,
//! `[ai.escalation] when`), spliced the way the roles are. Pure: writes nothing.

use super::user_ai::{ProfileChange, splice_table};
use super::user_profiles::ProfileEdits;

fn quoted(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

fn array(names: &[String]) -> String {
    let items: Vec<String> = names.iter().map(|name| quoted(name)).collect();
    format!("[{}]", items.join(", "))
}

/// What the file says now at `table.key`, as text.
fn current(content: &str, table: &str, key: &str) -> Option<String> {
    let parsed: toml::Table = toml::from_str(content).ok()?;
    let mut node = parsed.get("ai")?;
    for part in table.split('.').skip(1) {
        node = node.get(part)?;
    }
    match node.get(key)? {
        toml::Value::String(text) => Some(text.clone()),
        toml::Value::Array(items) => Some(
            items
                .iter()
                .filter_map(toml::Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
        ),
        _ => None,
    }
}

/// Applies the route edits of `edits` onto `content`, with a change row for
/// each value that actually moved.
pub(super) fn apply(content: &str, edits: &ProfileEdits) -> (String, Vec<ProfileChange>) {
    let mut content = content.to_owned();
    let mut changes = Vec::new();
    let mut set = |table: &str, key: &str, value: Option<(String, String)>| {
        let before = current(&content, table, key);
        let (rendered, shown) = match value {
            Some((rendered, shown)) => (Some(rendered), Some(shown)),
            None => (None, None),
        };
        content = splice_table(&content, table, &[(key, rendered)]);
        if before != shown {
            changes.push(ProfileChange {
                path: format!("{table}.{key}"),
                before,
                after: shown,
            });
        }
    };
    if let Some(chain) = &edits.fallback {
        let value = (!chain.is_empty()).then(|| (array(chain), chain.join(", ")));
        set("ai.roles", "fallback", value);
    }
    if let Some(auto) = &edits.review_auto {
        set("ai.review", "auto", Some((quoted(auto), auto.clone())));
    }
    if let Some(when) = &edits.escalation_when {
        set("ai.escalation", "when", Some((quoted(when), when.clone())));
    }
    (content, changes)
}
