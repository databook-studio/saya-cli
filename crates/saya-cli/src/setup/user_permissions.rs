//! The user config's on/off keys a host asks to change (`[permissions]
//! allow_bypass_in_editors`, `[memory] choices`): spliced into the file the way
//! the `[ai]` edits are (every other line byte for byte) and checked by the
//! real parser and resolver before anything is offered. Pure: writes nothing.
//! The keys are the user's alone; this edits the user file and no other.

use std::path::Path;

use super::user_ai::{ProfileChange, UserAiPlan, splice_table};
use super::{SetupError, plan};

/// One such key, with the value it has when the file says nothing.
pub(crate) struct Flag {
    pub(crate) table: &'static str,
    pub(crate) key: &'static str,
    pub(crate) unstated: bool,
}

pub(crate) const BYPASS: Flag = Flag {
    table: "permissions",
    key: "allow_bypass_in_editors",
    unstated: false,
};

pub(crate) const CHOICES: Flag = Flag {
    table: "memory",
    key: "choices",
    unstated: true,
};

fn stated(content: &str, flag: &Flag) -> Result<Option<bool>, SetupError> {
    let table: toml::Table = toml::from_str(content).map_err(|why| unsafe_edit(flag, why))?;
    Ok(table
        .get(flag.table)
        .and_then(|table| table.get(flag.key))
        .and_then(toml::Value::as_bool))
}

fn unsafe_edit(flag: &Flag, why: impl std::fmt::Display) -> SetupError {
    SetupError::InvalidResult(format!(
        "config.toml could not be edited safely ({why}); edit its [{}] table by hand",
        flag.table
    ))
}

/// Sets `flag` to `value` on `plan`'s content, with a change row when the
/// file's own statement moves.
pub(crate) fn apply(
    dir: &Path,
    planned: &mut UserAiPlan,
    flag: &Flag,
    value: bool,
) -> Result<(), SetupError> {
    let before = stated(&planned.content, flag)?;
    if before == Some(value) || (before.is_none() && value == flag.unstated) {
        return Ok(());
    }
    let content = splice_table(
        &planned.content,
        flag.table,
        &[(flag.key, Some(value.to_string()))],
    );
    if stated(&content, flag)? != Some(value) {
        return Err(unsafe_edit(flag, format!("{} did not take", flag.key)));
    }
    plan::validate_config_content(&content, None, &plan::connections_seen(dir, &[])?)?;
    planned.content = content;
    planned.profile_changes.push(ProfileChange {
        path: format!("{}.{}", flag.table, flag.key),
        before: before.map(|value| value.to_string()),
        after: Some(value.to_string()),
    });
    Ok(())
}
