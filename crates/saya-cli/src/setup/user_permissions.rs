//! The user config's `[permissions] allow_bypass_in_editors` a host asks to
//! change: spliced into the file the way the `[ai]` edits are (every other
//! line byte for byte) and checked by the real parser and resolver before
//! anything is offered. Pure: writes nothing. The key is the user's alone;
//! this edits the user file and no other.

use std::path::Path;

use super::user_ai::{ProfileChange, UserAiPlan, splice_table};
use super::{SetupError, plan};

/// The key's path as a plan row shows it.
pub(crate) const PATH: &str = "permissions.allow_bypass_in_editors";

fn stated(content: &str) -> Result<Option<bool>, SetupError> {
    let table: toml::Table = toml::from_str(content).map_err(unsafe_edit)?;
    Ok(table
        .get("permissions")
        .and_then(|permissions| permissions.get("allow_bypass_in_editors"))
        .and_then(toml::Value::as_bool))
}

fn unsafe_edit(why: impl std::fmt::Display) -> SetupError {
    SetupError::InvalidResult(format!(
        "config.toml could not be edited safely ({why}); edit its [permissions] table by hand"
    ))
}

/// Sets the key to `allow` on `plan`'s content, with a change row when the
/// file's own statement moves. Off when the file says nothing is no change.
pub(crate) fn apply(dir: &Path, planned: &mut UserAiPlan, allow: bool) -> Result<(), SetupError> {
    let before = stated(&planned.content)?;
    if before == Some(allow) || (before.is_none() && !allow) {
        return Ok(());
    }
    let content = splice_table(
        &planned.content,
        "permissions",
        &[("allow_bypass_in_editors", Some(allow.to_string()))],
    );
    if stated(&content)? != Some(allow) {
        return Err(unsafe_edit("allow_bypass_in_editors did not take"));
    }
    plan::validate_config_content(&content, None, &plan::connections_seen(dir, &[])?)?;
    planned.content = content;
    planned.profile_changes.push(ProfileChange {
        path: PATH.to_owned(),
        before: before.map(|value| value.to_string()),
        after: Some(allow.to_string()),
    });
    Ok(())
}
