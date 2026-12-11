//! The reads and writes a surface command states that are not the session's own
//! state: the panel, the schema, a saved session, a preference, a contract, a
//! recovery record, the configuration check, the permission view, a grant
//! statement, and the two query-shaped reads.
//!
//! Every arm calls the operation the line front's loop calls, with the same
//! arguments, and lands what it printed as one transcript entry — a notice when
//! it succeeded, an error when it did not. The printed-output operations are
//! captured through the crate's one seam ([`crate::commands::capture_output`]),
//! the same one the surface's `/investigation` already uses, so a shared
//! operation needs no second rendering to reach this surface.

use super::ops::{Asked, OpsDeps};
#[cfg(feature = "databases")]
use super::ops_work_io::captured;
#[cfg(feature = "databases")]
use super::ops_work_io::{EXPLAIN_NEEDS_A_STATEMENT, statement};
use super::ops_work_io::{block_on, section_answer};
use crate::chat::ops_status::Section;

/// One shared operation the port performs off the loop's thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Work {
    /// `/status`, and the two aliases that open one of its sections.
    Status(Option<Section>),
    #[cfg(feature = "databases")]
    /// `/schema [refresh]` — the schema view, or a refresh of it.
    Schema { refresh: bool },
    #[cfg(feature = "databases")]
    /// `/explain [sql]` — the statement's plan.
    Explain(String),
    /// `/sessions`, `/sessions list` — the shared saved-session listing.
    SessionsList,
    /// `/sessions delete <id>` — the shared delete, never prompting.
    SessionsDelete(String),
    /// `/sessions export [<path>] [--overwrite]` — the shared export of this
    /// session's own record.
    SessionsExport(crate::slash::SessionsExportRequest),
    /// `/preferences …` — the worktree's project preferences.
    Preferences(crate::cli::PreferencesCommand),
    #[cfg(feature = "databases")]
    /// `/contracts …` — the knowledge store's one operation.
    Contracts(crate::slash::ContractsRequest),
    /// `/diff` — the whole session's net change, read for the changes pane.
    SessionDiff,
    /// `/recovery …` — the session's per-edit recovery store.
    Recovery(crate::commands::recovery::RecoveryCommand),
    /// `/doctor` — the configuration check.
    Doctor,
    /// `/permissions` — one read-only view of what this session may do.
    Permissions(crate::slash::PermissionsRequest),
    /// `/allow <scopes…>` — seed the session's grant store.
    Allow(Vec<String>),
    #[cfg(feature = "databases")]
    /// `/sql <query>` — one bounded read-only statement.
    Sql(String),
    #[cfg(feature = "databases")]
    /// `/investigation …` — saved investigations.
    Investigation(crate::cli::InvestigationCommand),
}

/// The whole-session diff the pane paints, or the words `/diff` says instead —
/// the one operation the slash command's text is rendered from.
pub(crate) fn session_diff(
    deps: &OpsDeps,
) -> Result<crate::commands::recovery::SessionDiff, (bool, String)> {
    let (store, session_id, _) = deps.recovery.parts();
    let universe = deps.universe.workspace();
    crate::commands::recovery::session_view(
        &store,
        &session_id,
        universe.as_deref(),
        deps.recovery.is_enabled(),
    )
}

/// The words of a refused or empty session diff, as the answer they are.
pub(crate) fn asked((ok, words): (bool, String)) -> Asked {
    if ok {
        Asked::Notice(words)
    } else {
        Asked::Error(words)
    }
}

/// Performs one shared operation and answers with the words it produced.
pub(crate) fn perform(deps: &OpsDeps, work: Work) -> Asked {
    match work {
        Work::Status(None) => {
            let runtime = deps.runtime.current();
            let state = deps.state();
            Asked::Notice(crate::chat::ops_status::panel_text(
                &state,
                &runtime,
                &deps.store,
                deps.root.as_deref(),
            ))
        }
        Work::Status(Some(section)) => Asked::Notice(section_answer(deps, section)),
        Work::Doctor => Asked::Notice(crate::config::doctor::summary(&deps.runtime.current())),
        Work::SessionsList => {
            match crate::interactive::session::commands::sessions_list_text(
                &deps.store,
                &crate::interactive::session::lifecycle::paths::default_session_dir(),
            ) {
                Ok(text) => Asked::Notice(text),
                Err(text) => Asked::Error(text),
            }
        }
        Work::SessionsDelete(id) => {
            let id = id.as_str();
            let my_id = deps.state().id.clone();
            let (ok, text) = crate::interactive::session::commands::sessions_delete_text(
                &deps.store,
                &crate::interactive::session::lifecycle::paths::default_session_dir(),
                &crate::commands::coding::job_records::root(),
                id,
                Some(&my_id),
            );
            if ok {
                Asked::Notice(text)
            } else {
                Asked::Error(text)
            }
        }
        Work::SessionsExport(request) => {
            let record = deps.state().redacted();
            let (ok, text) = crate::interactive::session::commands::sessions_export_text(
                &record,
                &crate::interactive::session::lifecycle::paths::default_session_dir(),
                &request,
            );
            if ok {
                Asked::Notice(text)
            } else {
                Asked::Error(text)
            }
        }
        Work::Preferences(command) => {
            let root = deps.root.clone();
            let (code, text) = block_on(crate::commands::preferences::run_in_session(
                command,
                root.as_deref(),
                &deps.state_db,
            ));
            if code == 0 {
                Asked::Notice(text)
            } else {
                Asked::Error(text)
            }
        }
        #[cfg(feature = "databases")]
        Work::Contracts(request) => {
            let runtime = deps.runtime.current();
            captured(
                crate::commands::run_contracts_request(
                    request,
                    &runtime,
                    deps.format,
                    &deps.state_db,
                ),
                |code| code == 0,
            )
        }
        Work::SessionDiff => match session_diff(deps) {
            Ok(diff) => Asked::Notice(crate::commands::recovery::render_session_diff(&diff)),
            Err(said) => asked(said),
        },
        Work::Recovery(command) => {
            let universe = deps.universe.workspace();
            let now = crate::interactive::session::continuation::now_unix_ms();
            let (ok, text) = crate::commands::recovery::run_recovery(
                command,
                &deps.recovery,
                universe.as_deref(),
                now,
            );
            if ok {
                Asked::Notice(text)
            } else {
                Asked::Error(text)
            }
        }
        Work::Permissions(request) => {
            let denied = deps.universe.approval_facts().denied_programs;
            let mut state = deps.state();
            let saved = crate::always_allow::store_for_launch();
            let text = crate::chat::ops_permissions_saved::answer_with_saved(
                &mut state,
                request,
                deps.policy.mode(),
                deps.policy.grants(),
                &denied,
                saved.as_ref(),
            );
            Asked::Notice(text)
        }
        Work::Allow(tokens) => {
            let facts = deps.universe.approval_facts();
            match crate::interactive::session::permissions::grants::allow(
                &tokens,
                &facts,
                deps.policy.grants(),
                &deps.journal,
            ) {
                Ok(text) => Asked::Notice(text),
                Err(text) => Asked::Error(text),
            }
        }
        #[cfg(feature = "databases")]
        Work::Schema { refresh } => {
            let runtime = deps.runtime.current();
            let profile = deps.state().profile.clone();
            captured(
                crate::interactive::session_schema::run(
                    &runtime,
                    profile.as_deref(),
                    refresh,
                    false,
                    deps.format,
                    &deps.state_db,
                ),
                |completed| completed,
            )
        }
        #[cfg(feature = "databases")]
        Work::Sql(sql) => statement(deps, sql),
        #[cfg(feature = "databases")]
        Work::Explain(sql) => {
            if sql.trim().is_empty() {
                return Asked::Notice(EXPLAIN_NEEDS_A_STATEMENT.to_owned());
            }
            statement(deps, format!("EXPLAIN {sql}"))
        }
        #[cfg(feature = "databases")]
        Work::Investigation(command) => {
            let runtime = deps.runtime.current();
            captured(
                crate::commands::run_investigation(
                    command,
                    &runtime,
                    deps.format,
                    false,
                    &deps.state_db,
                ),
                |code| code == 0,
            )
        }
    }
}
