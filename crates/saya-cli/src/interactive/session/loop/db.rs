//! The database slash commands the session loop runs: the shared schema, SQL,
//! contract and investigation operations, with the headless REPL's own
//! refusals.

use super::{ActionParts, TurnContext, TurnOutcome, action_parts, block_on, persist, session_emit};
use crate::config::runtime::RuntimeConfig;
use crate::interactive::session::commands::SessionAction;
use crate::slash::db::DbSlash;

/// Runs one database command the session loop intercepts.
pub(super) fn finish(
    command: DbSlash,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    match command {
        DbSlash::Schema(refresh) => handle_schema(refresh, ctx),
        DbSlash::Sql(sql) => handle_sql(sql, ctx),
        DbSlash::Contracts(request) => handle_contracts(request, ctx),
        DbSlash::Investigation(command) => handle_investigation(command, ctx),
        // The rest state themselves (the TUI-only refusals, the profile
        // commands the state layer already answered): the generic tail.
        other => super::finish_generic(SessionAction::Db(other), ctx),
    }
}

fn handle_schema(
    refresh: bool,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let terminal = ctx.terminal;
    let ActionParts {
        state,
        runtime,
        format,
        state_db,
        store,
        save_refused,
        ..
    } = action_parts(ctx);
    let runtime: &RuntimeConfig = &runtime;
    let completed = block_on(crate::interactive::session_schema::run(
        runtime,
        state.profile.as_deref(),
        refresh,
        terminal,
        format,
        state_db,
    ))?;
    if let Some(outcome) = persist(state, store, format, save_refused)? {
        return Ok(outcome);
    }
    Ok(if completed {
        TurnOutcome::Completed
    } else {
        TurnOutcome::Errored
    })
}

fn handle_sql(
    sql: String,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let terminal = ctx.terminal;
    let ActionParts {
        state,
        runtime,
        format,
        store,
        save_refused,
        ..
    } = action_parts(ctx);
    let runtime: &RuntimeConfig = &runtime;
    block_on(crate::interactive::session_sql::run(
        runtime,
        state.profile.as_deref(),
        &sql,
        terminal,
        format,
    ))?;
    if let Some(outcome) = persist(state, store, format, save_refused)? {
        return Ok(outcome);
    }
    Ok(TurnOutcome::Completed)
}

fn handle_contracts(
    request: crate::slash::db::ContractsRequest,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let ActionParts {
        state,
        runtime,
        format,
        state_db,
        store,
        save_refused,
        ..
    } = action_parts(ctx);
    let runtime: &RuntimeConfig = &runtime;
    // The slash adapter hands the translated request to the same
    // `run_contracts` dispatcher the headless `saya contracts` path uses, plus
    // the one-line note a deprecated spelling states (printed once, there);
    // the captured output goes to the terminal through the shared `emit` seam.
    let code = block_on(crate::commands::db::run_contracts_request(
        request, runtime, format, state_db,
    ))?;
    if let Some(outcome) = persist(state, store, format, save_refused)? {
        return Ok(outcome);
    }
    Ok(if code == 0 {
        TurnOutcome::Completed
    } else {
        TurnOutcome::Errored
    })
}

fn handle_investigation(
    command: crate::cli::InvestigationCommand,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let terminal = ctx.terminal;
    let ActionParts {
        state,
        runtime,
        format,
        state_db,
        store,
        save_refused,
        ..
    } = action_parts(ctx);
    let runtime: &RuntimeConfig = &runtime;
    // The headless REPL has no last query to save from (invariant 3): a
    // save with neither `--sql` nor `--file` would fall through to the
    // shared operation's stdin read, and stdin here is the REPL's own
    // input — so the save is refused before the operation runs. Every
    // other subcommand goes to the same `run_investigation` dispatcher
    // the clap path uses, captured output and all; `terminal` is the
    // can-prompt answer the `/sql` arm passes.
    if let crate::cli::InvestigationCommand::Save {
        sql: None,
        file: None,
        ..
    } = &command
    {
        session_emit::emit_action(
            SessionAction::Error(
                "investigation save needs the SQL here: pass --sql <SQL> or \
                 --file <PATH>"
                    .into(),
            ),
            format,
            state,
            store,
        )?;
        if let Some(outcome) = persist(state, store, format, save_refused)? {
            return Ok(outcome);
        }
        return Ok(TurnOutcome::Errored);
    }
    let code = block_on(crate::commands::db::run_investigation(
        command, runtime, format, terminal, state_db,
    ))?;
    if let Some(outcome) = persist(state, store, format, save_refused)? {
        return Ok(outcome);
    }
    Ok(if code == 0 {
        TurnOutcome::Completed
    } else {
        TurnOutcome::Errored
    })
}
