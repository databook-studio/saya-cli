/// The one per-turn entry every headless path shares: the piped loop
/// pre-trims each line (`handle_line`), while `--turn-file` passes the file
/// bytes verbatim (no trimming, no blank-line skipping). An empty turn here
/// is an errored turn — the stream names it and the caller exits non-zero —
/// never silent success.
fn handle_line_verbatim(
    line: &str,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let state = &mut *ctx.state;
    let runtime_handle = Arc::clone(&ctx.runtime);
    let runtime: &RuntimeConfig = &runtime_handle;
    let store = ctx.store;
    let format = ctx.format;
    let session = &mut *ctx.session;
    let save_refused = &mut ctx.save_refused;
    if line.trim().is_empty() {
        // Piped input treats blank lines as no-ops. `read_turn_file` rejects
        // an all-blank file before this entry is reached.
        return Ok(TurnOutcome::Completed);
    }
    // The line as typed, never a command file's expansion of it.
    state.typed.record(line);
    // A user-authored command (`<config home>/commands/`, `.saya/commands/`)
    // resolves BEFORE the built-in parser and its expansion is never re-parsed
    // as a slash command: a command file — the project's is untrusted input —
    // can only ever produce a user message, never a config, tool, or
    // permission change. A refused file says why and ends the turn errored.
    let mut user_prompt = match state.user_commands.route(line) {
        crate::slash::user_commands::UserLine::Builtin => None,
        crate::slash::user_commands::UserLine::Prompt(prompt) => Some(prompt),
        crate::slash::user_commands::UserLine::Refused(message) => {
            session_emit::emit_action(SessionAction::Error(message), format, state, store)?;
            if let Some(outcome) = persist(state, store, format, save_refused)? {
                return Ok(outcome);
            }
            return Ok(TurnOutcome::Errored);
        }
    };
    // A malformed or unknown slash command must not tear down the whole session:
    // surface the parse error (which may carry a "did you mean" hint) and keep looping.
    let mut parsed = match user_prompt {
        Some(_) => None,
        // A skill line is a message; the run loads the skill for it.
        None if state.skills.named(line).is_some() => None,
        None => match crate::slash::parse_slash_command_where(line, |name| {
            use crate::slash::catalog::{Surface, runs_on};
            runs_on(name, Surface::Line)
        }) {
            Ok(parsed) => parsed,
            Err(error) => {
                session_emit::emit_action(
                    SessionAction::Error(error.to_string()),
                    format,
                    state,
                    store,
                )?;
                if let Some(outcome) = persist(state, store, format, save_refused)? {
                    return Ok(outcome);
                }
                return Ok(TurnOutcome::Errored);
            }
        },
    };
    // `/init` is a turn with a built-in prompt, not a state change: the one
    // shared operation words the prompt (or the refusal for a session with no
    // workspace) and the turn below sends it like a user command's expansion.
    // `/review` is the same turn, held read-only until it settles.
    let mut review = false;
    if let Some(crate::slash::SlashCommand::Init(extra) | crate::slash::SlashCommand::Review(extra)) =
        &parsed
    {
        review = matches!(parsed, Some(crate::slash::SlashCommand::Review(_)));
        let asked = if review {
            crate::slash::review::request(session.root(), extra)
        } else {
            crate::slash::init::request(session.root(), extra)
        };
        match asked {
            Ok(prompt) => {
                user_prompt = Some(prompt);
                parsed = None;
            }
            Err(refusal) => {
                session_emit::emit_action(SessionAction::Error(refusal), format, state, store)?;
                if let Some(outcome) = persist(state, store, format, save_refused)? {
                    return Ok(outcome);
                }
                return Ok(TurnOutcome::Errored);
            }
        }
    }
    let action = match parsed {
        Some(command) => {
            // A slash command may change the facts a run is composed from — the
            // mode, the tool list, the model, the connections — so the run the
            // loop composed for the first plain line is given up here, and that
            // line composes the run it asks for exactly as it always did.
            if let Some(prepared) = ctx.prepared.take() {
                prepared.abandon();
            }
            // The answering context before and after the command decides
            // whether this command changed it: a changed key retires the
            // question authority once the command's message is produced, an
            // unchanged key leaves a pending clarification untouched.
            //
            // `/clear` forgets the conversation the run replays, and the state
            // layer cannot do that alone: the session's own compaction clears
            // its latch and rolls the run over with nothing, through the same
            // operation `/compact` reports through.
            let clearing = matches!(command, crate::slash::SlashCommand::Clear);
            let before = state.context_key();
            // The facts a run is composed from, as the command finds them: a
            // command that changes one restates the open run below.
            let before_overrides = state.prompt_overrides();
            let action = if matches!(command, crate::slash::SlashCommand::Escalate) {
                // The same operation `_saya/session/escalate` and the full-screen
                // surface perform; the restate below puts the run on its endpoint.
                match crate::interactive::session::phase::escalate(
                    state,
                    &runtime.resolved,
                    &runtime.secret_resolver(),
                ) {
                    Ok(switch) => SessionAction::Message(format!(
                        "escalate: {} {}",
                        switch.provider, switch.model
                    )),
                    Err(refusal) => SessionAction::Error(refusal),
                }
            } else {
                state.apply(
                command,
                &runtime
                    .connections
                    .profiles
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>(),
            )
            };
            state.abandon_question_when_context_changed(&before, session);
            if clearing && let Some(chat) = ctx.chat.as_ref()
                && let Some(action) = chat.clear().action()
            {
                session_emit::emit_action(action, format, state, store)?;
            }
            // A command that changed the model, the provider, the connection or
            // the privacy setting restates the open run at once: the next request
            // of this same conversation is composed from the state the command
            // stated, with every settled turn replayed into it. Before the first
            // turn the run holds no conversation, and is given up instead — the
            // rule `Line::restate` states for both fronts.
            let after_overrides = state.prompt_overrides();
            if after_overrides != before_overrides
                && let Some(chat) = ctx.chat.as_ref()
            {
                let said = chat.restate(after_overrides);
                state.run = chat.run_link();
                if let Some(action) = said.action() {
                    session_emit::emit_action(action, format, state, store)?;
                }
            }
            action
        }
        None => {
            // The user message the turn carries is a turn of the session's run:
            // a user command's expansion, or the typed line itself. The
            // expansion is what the run sees — the typed `/name …` is only how
            // it was asked for. Everything the turn prints (the streamed answer,
            // its tool steps, the settled wording) is the line front's; this
            // entry keeps the loop's own bookkeeping.
            let line = user_prompt.as_deref().unwrap_or(line).to_owned();
            return handle_message(&line, review, ctx);
        }
    };
    if matches!(action, SessionAction::Exit) {
        return Ok(TurnOutcome::Exit);
    }
    finish_action(action, ctx)
}
