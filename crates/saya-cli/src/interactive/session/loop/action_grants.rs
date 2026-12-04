fn handle_allow(
    tokens: Vec<String>,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let ActionParts {
        state,
        runtime,
        session,
        format,
        store,
        save_refused,
        ..
    } = action_parts(ctx);
    let runtime: &RuntimeConfig = &runtime;
    // `/allow <scopes…>` seeds the session's one grant store through the
    // shared behaviour — the same parser, the session surface, and the
    // same composition the prompts state: a token the session composed
    // no capability for is refused there too, never seeded. A refused
    // scope is an error and seeds nothing; `/allow none` seeds nothing
    // and says so. Each newly seeded token is journalled once by the
    // shared behaviour; a failed journal write changes no grant and is
    // said in the message.
    let outcome = match crate::interactive::session::permissions::grants::allow(
        &tokens,
        &session.universe().approval_facts(runtime),
        session.policy().grants(),
        &session.journal(),
    ) {
        Ok(message) => {
            session_emit::emit_action(SessionAction::Message(message), format, state, store)?;
            TurnOutcome::Completed
        }
        Err(error) => {
            session_emit::emit_action(SessionAction::Error(error), format, state, store)?;
            TurnOutcome::Errored
        }
    };
    if let Some(outcome) = persist(state, store, format, save_refused)? {
        return Ok(outcome);
    }
    Ok(outcome)
}

fn handle_permissions(
    request: crate::slash::PermissionsRequest,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let ActionParts {
        state,
        runtime,
        session,
        format,
        store,
        save_refused,
        ..
    } = action_parts(ctx);
    let runtime: &RuntimeConfig = &runtime;
    // `/permissions` — one read-only view through the shared
    // `chat::ops_permissions` renderer the TUI prints too: the mode and the
    // grant store are the engine's own, the deny list is the runtime's, and
    // nothing here probes a provider, a database or the network. `/grants`
    // states the same request with its alias spelling, so its note rides the
    // one view.
    let denied = session.universe().approval_facts(runtime).denied_programs;
    session_emit::emit_action(
        SessionAction::Message(crate::chat::ops_permissions_saved::answer_with_saved(
            state,
            request,
            session.policy().mode(),
            session.policy().grants(),
            &denied,
            crate::always_allow::store_for_launch().as_ref(),
        )),
        format,
        state,
        store,
    )?;
    if let Some(outcome) = persist(state, store, format, save_refused)? {
        return Ok(outcome);
    }
    Ok(TurnOutcome::Completed)
}

fn handle_context(ctx: &mut TurnContext) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let ActionParts {
        state,
        runtime,
        session,
        format,
        store,
        save_refused,
        ..
    } = action_parts(ctx);
    let runtime: &RuntimeConfig = &runtime;
    // `/context` opens the panel's Instructions section — the instruction
    // sources the next request would load: names, sizes, short digests,
    // truncation and redaction flags, and skip/omit reasons — through the one
    // shared renderer the TUI prints too, under the one heading and with the
    // alias's note. Never the file text. The view needs the runtime's settings
    // and the session's workspace root, so it is intercepted here like /grants.
    session_emit::emit_action(
        SessionAction::Message(crate::chat::ops_status::instructions_answer(
            state,
            runtime,
            session.root(),
        )),
        format,
        state,
        store,
    )?;
    if let Some(outcome) = persist(state, store, format, save_refused)? {
        return Ok(outcome);
    }
    Ok(TurnOutcome::Completed)
}
