fn action_outcome(action: &SessionAction) -> TurnOutcome {
    match action {
        SessionAction::Exit => TurnOutcome::Exit,
        SessionAction::Error(_)
        | SessionAction::Cancelled
        | SessionAction::NotImplemented(_) => TurnOutcome::Errored,
        SessionAction::Db(command) if command.tui_only().is_some() => TurnOutcome::Errored,
        _ => TurnOutcome::Completed,
    }
}
