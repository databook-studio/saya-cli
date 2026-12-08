impl TurnContext<'_> {
    /// Opens the run the session's first line is a turn of: the one the loop
    /// composed while the operator was still at the prompt, or — when it did
    /// not, because a slash command made it stale or there was none — one
    /// composed here over the same facts. One opener for a message and for a
    /// `!` command, which needs the run's shell before any message has asked for
    /// one.
    fn open_chat(
        &mut self,
        tasks: &crate::interactive::session::tasks::SessionTasks,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let opened = match self.prepared.take() {
            Some(prepared) => prepared.adopt(),
            None => {
                let parts = first_message_parts(
                    &*self.state,
                    &*self.session,
                    Arc::clone(&self.runtime),
                    self.state_db,
                    self.format,
                    self.terminal,
                    tasks.clone(),
                )?;
                // One opener for both surfaces: the loop's first line asks the
                // decision the full-screen launch asks, and enters the run it
                // opens.
                LineChat::begin(parts, surface_record(&*self.state))
            }
        };
        let chat = match opened {
            Ok(Begun::Open { chat, said }) => {
                if let Some(said) = said {
                    session_emit::emit_action(
                        SessionAction::Message(said),
                        self.format,
                        self.state,
                        self.store,
                    )?;
                }
                *chat
            }
            // One sentence, and the process leaves: the refusal is the job's,
            // and this surface takes no further turn on it.
            Ok(Begun::Refused { sentence }) => return Err(sentence.into()),
            Err(error) => return Err(error.into()),
        };
        // The record names the run the session belongs to: lineage only.
        self.state.run = chat.run_link();
        self.chat = Some(chat);
        Ok(())
    }
}

/// `!command` on the plain loop: one command the user typed, run in the run's
/// own shell under the policy a model call meets, printed as a command block and
/// noted for the next message's request. No turn starts. Plan mode runs nothing.
fn handle_bang(
    command: &str,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let mode = crate::interactive::session::permissions::mode::current(&*ctx.state)
        .unwrap_or(saya_agent::PermissionMode::Ask);
    let ran = match crate::chat::bang::admit(mode) {
        Err(words) => crate::chat::bang::Ran::refused(command, words),
        Ok(()) => {
            let tasks = ctx.session.universe().tasks();
            if ctx.chat.is_none() {
                ctx.open_chat(&tasks)?;
            }
            match ctx.chat.as_ref() {
                Some(chat) => chat.bang(command),
                None => crate::chat::bang::Ran::refused(command, "the session has no run"),
            }
        }
    };
    let (action, outcome) = if ran.ran() {
        (SessionAction::Message(ran.block_text()), TurnOutcome::Completed)
    } else {
        (SessionAction::Error(ran.block_text()), TurnOutcome::Errored)
    };
    say_and_persist(action, outcome, ctx)
}

/// Says one line through the session's emit seam and saves the record.
fn say_and_persist(
    action: SessionAction,
    outcome: TurnOutcome,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    session_emit::emit_action(action, ctx.format, ctx.state, ctx.store)?;
    if let Some(overridden) = persist(ctx.state, ctx.store, ctx.format, &mut ctx.save_refused)? {
        return Ok(overridden);
    }
    Ok(outcome)
}
