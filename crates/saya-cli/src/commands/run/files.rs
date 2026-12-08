//! The run directory's spec record (`spec.json`), which `saya run show` of a
//! run from before runs became jobs reads back. Nothing here writes: new work
//! is a job, and no new run directory is created.

use saya_types::RunSpec;
use std::path::Path;

const SPEC_FILE: &str = "spec.json";

/// Loads a run's spec; the error text names the missing file cleanly.
pub(super) fn load_spec(dir: &Path) -> Result<RunSpec, String> {
    let path = dir.join(SPEC_FILE);
    let raw = std::fs::read_to_string(&path)
        .map_err(|error| format!("run spec ({SPEC_FILE}) could not be read: {error}"))?;
    serde_json::from_str(&raw).map_err(|error| format!("run spec is unreadable: {error}"))
}
