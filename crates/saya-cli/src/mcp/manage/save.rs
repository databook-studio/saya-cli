//! Planning a change to the user's file and writing it, for a surface that
//! changes nothing but servers.

use std::path::Path;

use crate::setup::user_ai::{UserAiPlan, plan_edits};
use crate::setup::user_mcp::{self, McpChange};
use crate::setup::{CONFIG_FILE, SetupError, commit_expecting};

/// The file as it would be, and the stored keys nothing would name any more.
pub(crate) fn planned_change(
    dir: &Path,
    changes: &[McpChange],
) -> Result<(UserAiPlan, Vec<String>), SetupError> {
    let mut planned = plan_edits(dir, None, Vec::new())?;
    let unused = user_mcp::apply(dir, &mut planned, changes)?;
    Ok((planned, unused))
}

/// Writes the plan, refused if the file changed since it was made.
pub(crate) fn save(
    dir: &Path,
    planned: &UserAiPlan,
    reload: impl FnOnce() -> Result<(), String>,
) -> Result<(), SetupError> {
    let expected = [(CONFIG_FILE, planned.snapshot.as_deref())];
    commit_expecting(dir, &planned.setup_plan(), &expected, reload).map(|_| ())
}
