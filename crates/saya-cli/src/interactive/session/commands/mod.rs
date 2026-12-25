use crate::agent::turn_config::PromptOverrides;
use crate::interactive::session::state::SessionState;
use crate::slash::SlashCommand;
use saya_agent::AgentOutput;
use saya_agent::{ApprovalPolicy, PermissionMode};
use saya_store::FsSessionStore;
use std::path::Path;

#[cfg_attr(feature = "databases", path = "db.rs")]
#[cfg_attr(not(feature = "databases"), path = "db_none.rs")]
mod db;
pub(crate) mod pick_apply;

/// `/sessions list` — the shared saved-session listing for both surfaces.
/// `Ok` is the same text the headless `saya sessions list` prints (rows
/// newest first, pending deletions named separately, the storage root
/// last); `Err` is the failure message in the headless words.
pub(crate) fn sessions_list_text(
    store: &FsSessionStore,
    sessions_root: &Path,
) -> Result<String, String> {
    let listing = crate::interactive::session::lifecycle::resume::block_on(
        crate::commands::saved_sessions::list_sessions(store),
    )
    .map_err(|error| format!("could not list saved sessions: {error}"))?;
    Ok(crate::commands::saved_sessions::render_listing(
        &listing,
        crate::commands::saved_sessions::unix_ms_now(),
        sessions_root,
    ))
}

/// `/sessions delete <id>` — the shared delete outcome for both surfaces.
/// `true` when the delete completed (the REPL turn completes, the TUI
/// pushes a System block); `false` for every refusal or failure (the turn
/// errors, the TUI pushes an Error block). The message is the headless
/// `render_delete` wording, byte for byte. `current_session_id` is the
/// calling session's own id on both surfaces, so a session can never
/// delete itself underneath its owner. The job the record links goes with
/// the record when it is the session's own finished run; `jobs_root` is
/// where those jobs keep their records — the caller states it, so a test
/// can point the one operation at a tree it owns.
pub(crate) fn sessions_delete_text(
    store: &FsSessionStore,
    sessions_root: &Path,
    jobs_root: &Path,
    id: &str,
    current_session_id: Option<&str>,
) -> (bool, String) {
    let outcome = crate::commands::saved_sessions::delete_saved_session(
        store,
        sessions_root,
        jobs_root,
        id,
        current_session_id,
        false,
    );
    let (code, message) = crate::commands::saved_sessions::render_delete(&outcome, id);
    (code == 0, message)
}

/// `/sessions export [<path>] [--overwrite]` — the shared export of the
/// calling session's own record for every surface. `true` when the file was
/// written; the message is the headless `saya sessions export` wording, byte
/// for byte.
pub(crate) fn sessions_export_text(
    record: &saya_store::RedactedSession,
    sessions_root: &Path,
    request: &crate::slash::SessionsExportRequest,
) -> (bool, String) {
    let path = request.path.as_deref().map(Path::new);
    let outcome = crate::commands::saved_sessions::export::export_record(
        record,
        sessions_root,
        &crate::commands::saved_sessions::export::ExportRequest {
            path,
            overwrite: request.overwrite,
        },
    );
    let (code, message) = crate::commands::saved_sessions::export::render_export(&outcome);
    (code == 0, message)
}

/// The headless refusal for `/setup`: names the surface it needs and the
/// command to run instead. Shared by the loop arm so the wording has one
/// home; the TUI never uses it (there, `/setup` really runs).
pub(crate) const SETUP_TUI_ONLY_ERROR: &str =
    "Guided setup needs the full-screen terminal. Run `saya setup` from your shell.";

/// The answer `/undo` and `/rewind` get from a session that runs no job: the
/// run's checkpoints belong to a job, and this session's recorded edits are the
/// per-edit store, so the words name the store that does exist here.
pub(crate) const UNDO_NEEDS_A_RUN: &str = "`/undo` and `/rewind` restore a job run's checkpoints, and this session runs no job: its \
     recorded file edits are the per-edit store, where `/recovery list` shows them and \
     `/recovery restore <id>` puts one back";

include!("action.rs");

include!("apply.rs");

include!("state_text.rs");

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
