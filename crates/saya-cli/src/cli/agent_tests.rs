//! The one `saya start` grammar: a single positional is the task, two are
//! `<id> <task>`.

use crate::cli::{Cli, CodingCommand, Command};
use clap::{CommandFactory as _, Parser as _};

fn start(argv: &[&str]) -> Result<(String, String), clap::Error> {
    let cli = Cli::try_parse_from(argv)?;
    let Some(Command::Start(start)) = cli.command else {
        panic!("{argv:?} must parse a start");
    };
    let CodingCommand::Start { id, task, .. } = start.into_coding() else {
        unreachable!("a start request builds a start command");
    };
    Ok((id, task))
}

#[test]
fn a_single_positional_is_the_task_with_a_fresh_valid_id() {
    let (id, task) = start(&["saya", "start", "port the report"]).expect("one positional parses");
    assert_eq!(task, "port the report");
    saya_types::JobId::parse(&id).expect("the generated id is a valid job id");
    let (other, _) = start(&["saya", "start", "port the report"]).expect("parses again");
    assert_ne!(id, other, "each start gets its own id");
}

#[test]
fn two_positionals_still_mean_id_then_task() {
    let (id, task) =
        start(&["saya", "start", "job-a", "port the report"]).expect("two positionals parse");
    assert_eq!((id.as_str(), task.as_str()), ("job-a", "port the report"));
}

#[test]
fn flags_mix_with_either_form() {
    for argv in [
        ["saya", "start", "--write", "src/", "a task"].as_slice(),
        ["saya", "start", "a task", "--write", "src/"].as_slice(),
    ] {
        let (_, task) = start(argv).expect("flags and one positional parse");
        assert_eq!(task, "a task", "{argv:?}");
    }
}

#[test]
fn zero_or_three_positionals_are_refused() {
    assert!(start(&["saya", "start"]).is_err(), "a task is required");
    assert!(
        start(&["saya", "start", "a", "b", "c"]).is_err(),
        "at most an id and a task"
    );
}

#[test]
fn the_help_states_both_forms() {
    let mut command = Cli::command();
    let help = command
        .find_subcommand_mut("start")
        .expect("the start command exists")
        .render_long_help()
        .to_string();
    assert!(
        help.contains("[ID] <TASK>"),
        "usage names both forms: {help}"
    );
}
