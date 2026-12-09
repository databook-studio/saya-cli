//! `--worktree`: the short, additive spelling of the managed checkout. It is
//! exactly `--managed` wherever `--managed` parses, and it conflicts with
//! `--in-place` the same way.

use crate::cli::{Cli, CodingCommand, Command};
use clap::{CommandFactory as _, Parser as _};

fn start_managed(argv: &[&str]) -> Result<bool, clap::Error> {
    let cli = Cli::try_parse_from(argv)?;
    let Some(Command::Start(start)) = cli.command else {
        panic!("{argv:?} must parse a start");
    };
    let CodingCommand::Start { managed, .. } = start.into_coding() else {
        unreachable!("a start request builds a start command");
    };
    Ok(managed)
}

fn follow_up_managed(argv: &[&str]) -> Result<bool, clap::Error> {
    let cli = Cli::try_parse_from(argv)?;
    let Some(Command::FollowUp(follow_up)) = cli.command else {
        panic!("{argv:?} must parse a follow-up");
    };
    let CodingCommand::FollowUp { managed, .. } = follow_up.into_coding() else {
        unreachable!("a follow-up request builds a follow-up command");
    };
    Ok(managed)
}

#[test]
fn start_worktree_equals_managed() {
    assert!(start_managed(&["saya", "start", "--worktree", "a task"]).unwrap());
    assert!(start_managed(&["saya", "start", "--managed", "a task"]).unwrap());
    assert!(!start_managed(&["saya", "start", "a task"]).unwrap());
}

#[test]
fn start_checkout_equals_managed() {
    assert!(start_managed(&["saya", "start", "--checkout", "a task"]).unwrap());
    let error = start_managed(&["saya", "start", "--checkout", "--in-place", "a task"])
        .expect_err("the two launch modes conflict");
    assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
}

#[test]
fn start_worktree_conflicts_with_in_place_as_a_usage_error() {
    let error = start_managed(&["saya", "start", "--worktree", "--in-place", "a task"])
        .expect_err("the two launch modes conflict");
    assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
    assert_eq!(error.exit_code(), 2);
}

#[test]
fn follow_up_worktree_equals_managed() {
    let base = ["saya", "follow-up", "j1", "agent-a", "repair"];
    let mut argv = base.to_vec();
    argv.extend(["--expected-completion-sequence", "1", "--worktree"]);
    assert!(follow_up_managed(&argv).unwrap());
}

#[test]
fn job_start_worktree_parses_on_the_job_surface() {
    use crate::cli::CodingCommand as C;
    #[derive(clap::Parser)]
    struct Wrap {
        #[command(subcommand)]
        command: C,
    }
    let parsed =
        Wrap::try_parse_from(["w", "start", "j1", "a task", "--write", ".", "--worktree"]).unwrap();
    assert!(parsed.command.states_checkout());
}

#[test]
fn the_help_names_the_short_spelling_once() {
    let mut command = Cli::command();
    let help = command
        .find_subcommand_mut("start")
        .expect("the start command exists")
        .render_long_help()
        .to_string();
    assert!(help.contains("--worktree"), "{help}");
}
