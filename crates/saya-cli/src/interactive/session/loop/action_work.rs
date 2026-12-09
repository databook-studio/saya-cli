/// What one of the running-work commands asks of the run.
enum WorkAsk {
    List,
    Start(String),
    Stop(crate::slash::StopTarget),
}

/// `/work`, `/bg` and `/stop` on the line surface: the run's one `RunWork`
/// operation, said through the same seam every other command's words use. The
/// helper's own notices (finished, stopped by user) arrive through the front
/// as they happen.
fn handle_work(
    ask: WorkAsk,
    ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    let answer = match (ctx.chat.as_ref(), ask) {
        (Some(chat), WorkAsk::List) => Ok(chat.work_listing()),
        (Some(chat), WorkAsk::Start(task)) => chat.work_start(&task),
        (Some(chat), WorkAsk::Stop(target)) => chat.work_stop(&target),
        // No run is open yet: nothing runs, so nothing can start or stop. A
        // helper needs the run's job, and the first message opens it.
        (None, WorkAsk::List) => Ok(crate::chat::ops_work::NOTHING_RUNNING.to_owned()),
        (None, WorkAsk::Start(_)) => Err("send a message first: a background helper needs \
             the session's run, which opens with it"
            .to_owned()),
        (None, WorkAsk::Stop(_)) => Err(crate::chat::ops_work::NO_RUN.to_owned()),
    };
    let ActionParts {
        state,
        format,
        store,
        save_refused,
        ..
    } = action_parts(ctx);
    let failed = answer.is_err();
    let action = match answer {
        Ok(words) => SessionAction::Message(words),
        Err(words) => SessionAction::Error(words),
    };
    session_emit::emit_action(action, format, state, store)?;
    if let Some(outcome) = persist(state, store, format, save_refused)? {
        return Ok(outcome);
    }
    Ok(if failed {
        TurnOutcome::Errored
    } else {
        TurnOutcome::Completed
    })
}
