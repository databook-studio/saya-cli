fn handle_setup(ctx: &mut TurnContext) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let ActionParts {
        state,
        store,
        format,
        save_refused,
        ..
    } = action_parts(ctx);
    // The headless REPL has no terminal to hand over: the refusal names
    // the full-screen TUI and the shell command to run instead. An
    // errored turn, so `--turn-file` exits non-zero — the same shape as
    // the TUI-only refusals (`/export`, `/report`).
    session_emit::emit_action(
        SessionAction::Error(
            crate::interactive::session::commands::SETUP_TUI_ONLY_ERROR.to_owned(),
        ),
        format,
        state,
        store,
    )?;
    persist(state, store, format, save_refused)?;
    Ok(TurnOutcome::Errored)
}

fn handle_doctor(ctx: &mut TurnContext) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let ActionParts {
        state,
        runtime,
        format,
        store,
        save_refused,
        ..
    } = action_parts(ctx);
    let runtime: &RuntimeConfig = &runtime;
    // Same report the TUI's /doctor shows; runtime lives here.
    session_emit::emit_action(
        SessionAction::Message(crate::config::doctor::summary(runtime)),
        format,
        state,
        store,
    )?;
    if let Some(outcome) = persist(state, store, format, save_refused)? {
        return Ok(outcome);
    }
    Ok(TurnOutcome::Completed)
}

