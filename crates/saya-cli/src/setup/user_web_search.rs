//! The user config's `[web_search]` table, as a host asks to change it: set a
//! backend or remove it. Spliced into the file the way the `[ai]` edits are
//! and checked by the real parser and resolver. A key is only ever named. Pure:
//! writes nothing.

use std::path::Path;

use saya_config::{ConfigFile, WebSearchFile};

use super::user_ai::{ProfileChange, UserAiPlan, splice_table};
use super::{SetupError, plan};

/// Brave's own search address, used when none is given.
pub(crate) const BRAVE_ENDPOINT: &str = "https://api.search.brave.com/res/v1/web/search";

/// What to do with the table.
pub(crate) enum WebSearchChange {
    Remove,
    Set {
        brave: bool,
        endpoint: Option<String>,
        key_name: Option<String>,
    },
}

/// An address as it may be shown: no user, password, query or fragment, any of
/// which may carry a credential.
pub(crate) fn shown_endpoint(endpoint: &str) -> String {
    let Ok(mut url) = url::Url::parse(endpoint) else {
        return String::new();
    };
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}

fn unsafe_edit(why: impl std::fmt::Display) -> SetupError {
    SetupError::InvalidResult(format!(
        "config.toml could not be edited safely ({why}); edit its [web_search] table by hand"
    ))
}

fn table(content: &str) -> Result<WebSearchFile, SetupError> {
    ConfigFile::from_toml(content)
        .map(|file| file.web_search)
        .map_err(unsafe_edit)
}

/// The three settings as a change row states them.
fn stated(table: &WebSearchFile) -> [(&'static str, Option<String>); 3] {
    [
        ("provider", table.provider.clone()),
        ("endpoint", table.endpoint.as_deref().map(shown_endpoint)),
        (
            "api_key",
            table.api_key.as_ref().map(|key| key.redacted_label()),
        ),
    ]
}

fn quoted(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

/// The lines to set or drop, over what the file says `now`.
fn edits(
    now: &WebSearchFile,
    change: &WebSearchChange,
) -> Result<Vec<(&'static str, Option<String>)>, SetupError> {
    let WebSearchChange::Set {
        brave,
        endpoint,
        key_name,
    } = change
    else {
        return Ok(vec![
            ("provider", None),
            ("endpoint", None),
            ("api_key", None),
        ]);
    };
    let provider = if *brave { "brave" } else { "searxng" };
    let same = now.provider.as_deref() == Some(provider);
    let missing = |what: &str| SetupError::InvalidResult(what.to_owned());
    let mut edits = vec![("provider", Some(quoted(provider)))];
    match endpoint {
        Some(endpoint) => edits.push(("endpoint", Some(quoted(endpoint)))),
        None if same && now.endpoint.is_some() => {}
        None if *brave => edits.push(("endpoint", Some(quoted(BRAVE_ENDPOINT)))),
        None => return Err(missing("endpoint is required for searxng")),
    }
    match key_name {
        _ if !*brave => edits.push(("api_key", None)),
        Some(name) => edits.push(("api_key", Some(format!("{{ keyring = {} }}", quoted(name))))),
        None if same && now.api_key.is_some() => {}
        None => return Err(missing("keyName is required for brave")),
    }
    Ok(edits)
}

/// Applies `change` to `planned`'s content, with a change row per setting that
/// moves.
pub(crate) fn apply(
    dir: &Path,
    planned: &mut UserAiPlan,
    change: &WebSearchChange,
) -> Result<(), SetupError> {
    let before = table(&planned.content)?;
    let edits = edits(&before, change)?;
    let content = splice_table(&planned.content, "web_search", &edits);
    let after = table(&content)?;
    plan::validate_config_content(&content, None, &plan::connections_seen(dir, &[])?)?;
    for ((key, before), (_, after)) in stated(&before).into_iter().zip(stated(&after)) {
        if before != after {
            planned.profile_changes.push(ProfileChange {
                path: format!("web_search.{key}"),
                before,
                after,
            });
        }
    }
    planned.content = content;
    Ok(())
}
