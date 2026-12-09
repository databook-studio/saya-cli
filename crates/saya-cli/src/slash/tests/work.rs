// `/work`, `/bg` and `/stop`: the running-work commands. `/work` takes no
// argument, `/bg` takes the task verbatim, `/stop` takes one helper id or
// `all`; each has a catalogue row under the Jobs heading.

#[test]
fn work_takes_no_argument() {
    assert_eq!(parse_slash_command("/work"), Ok(Some(SlashCommand::Work)));
    let error = parse_slash_command("/work now").unwrap_err().0;
    assert!(error.contains("work takes no argument"), "{error}");
}

#[test]
fn bg_carries_its_task_verbatim_and_requires_one() {
    assert_eq!(
        parse_slash_command("/bg  map the   auth module "),
        Ok(Some(SlashCommand::Bg("map the   auth module".to_owned())))
    );
    let error = parse_slash_command("/bg").unwrap_err().0;
    assert!(error.contains("/bg <task>"), "{error}");
}

#[test]
fn stop_takes_one_helper_id_or_all() {
    assert_eq!(
        parse_slash_command("/stop all"),
        Ok(Some(SlashCommand::Stop(StopTarget::All)))
    );
    assert_eq!(
        parse_slash_command("/stop helper-2"),
        Ok(Some(SlashCommand::Stop(StopTarget::Helper(
            "helper-2".to_owned()
        ))))
    );
    for bad in ["/stop", "/stop a b"] {
        let error = parse_slash_command(bad).unwrap_err().0;
        assert!(error.contains("/stop <id|all>"), "{bad}: {error}");
    }
}

#[test]
fn the_running_work_commands_are_listed_under_jobs() {
    for name in ["work", "bg", "stop"] {
        let spec = catalog::all()
            .find(|spec| spec.name == name)
            .unwrap_or_else(|| panic!("/{name} has a catalogue row"));
        assert_eq!(spec.category, catalog::Category::Jobs, "/{name}");
        assert!(!spec.hidden, "/{name} is offered");
        assert!(spec.listed.is_some(), "/{name} is in /help");
    }
}
