/// Parses the `/work` tail: the command opens the running-work list and takes
/// no argument, so a trailing word is named rather than silently ignored.
fn parse_work(tail: &str) -> Result<(), SlashParseError> {
    if !tail.trim().is_empty() {
        return Err(SlashParseError(
            "work takes no argument: /work lists the running jobs and background helpers".into(),
        ));
    }
    Ok(())
}

/// Parses the `/bg` tail: the task, as typed. It is the helper's whole
/// assignment, so its interior spacing is kept.
fn parse_bg(tail: &str) -> Result<String, SlashParseError> {
    let task = tail.trim();
    if task.is_empty() {
        return Err(SlashParseError(
            "bg requires a task: /bg <task> starts a read-only explore helper in the background"
                .into(),
        ));
    }
    Ok(task.to_owned())
}

/// Parses the `/stop` tail: one helper's id, or `all`.
fn parse_stop(tail: &str) -> Result<StopTarget, SlashParseError> {
    let mut words = tail.split_whitespace();
    match (words.next(), words.next()) {
        (Some("all"), None) => Ok(StopTarget::All),
        (Some(id), None) => Ok(StopTarget::Helper(id.to_owned())),
        _ => Err(SlashParseError(
            "stop takes one helper: /stop <id|all> (the ids are listed by /work)".into(),
        )),
    }
}
