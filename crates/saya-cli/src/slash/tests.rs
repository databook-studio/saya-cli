use super::*;
#[cfg(feature = "databases")]
use crate::slash::db::{ExportFormat, ExportMode, ExportRequest};
include!("tests/catalog.rs");
include!("tests/hidden.rs");
include!("tests/commands.rs");
include!("tests/coding.rs");
#[cfg(feature = "databases")]
include!("tests/export.rs");
#[cfg(feature = "databases")]
include!("tests/export_report.rs");
#[cfg(feature = "databases")]
include!("tests/report.rs");
include!("tests/simple_commands.rs");
include!("tests/mode_tasks.rs");
include!("tests/mode_axis.rs");
include!("tests/contracts_verbs.rs");
include!("tests/preferences.rs");
include!("tests/notes_recovery.rs");
include!("tests/rewind.rs");
include!("tests/usage.rs");
include!("tests/continue_cmd.rs");
include!("tests/diff.rs");
include!("tests/sessions_export.rs");
include!("tests/skills.rs");
include!("tests/work.rs");
include!("tests/path_messages.rs");
