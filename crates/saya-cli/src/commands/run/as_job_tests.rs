//! `saya run` lowered onto a job: what each scope and budget becomes, and
//! what is refused before anything starts.

use super::as_job::lower;
use crate::cli::{Cli, Command, GlobalOptions};
use clap::Parser as _;

fn parse(args: &[&str]) -> (Command, GlobalOptions) {
    let mut argv = vec!["saya"];
    argv.extend_from_slice(args);
    let cli = Cli::try_parse_from(argv).expect("the arguments parse");
    (cli.command.expect("a subcommand"), cli.options)
}

fn lowered(args: &[&str]) -> Result<(crate::cli::StartCommand, GlobalOptions), String> {
    let (command, options) = parse(args);
    match lower(command, &options)? {
        (Command::Start(start), options, true) => Ok((start, options)),
        other => panic!("a fresh run lowers onto a start: {:?}", other.2),
    }
}

#[test]
fn the_goal_becomes_the_task_and_the_scopes_are_the_approval() {
    let (start, _) = lowered(&["run", "  fix the build ", "--allow", "none"]).unwrap();
    assert_eq!(start.words, vec!["fix the build".to_owned()]);
    assert!(start.approve, "the declared scopes approve the job");
    assert!(!start.plan, "a command-line job has no operator for a plan");
    assert!(start.write_paths.is_empty(), "`none` is a read-only job");
    assert!(start.fetch.is_empty());
}

#[test]
fn workspace_write_is_write_dot() {
    let (start, _) = lowered(&["run", "g", "--allow", "workspace-write"]).unwrap();
    assert_eq!(start.write_paths, vec![".".to_owned()]);
}

#[test]
fn fetch_and_sql_scopes_map_to_the_job_flags() {
    let (start, _) = lowered(&[
        "run",
        "g",
        "--allow",
        "fetch:HTTPS+Docs.Example.com,sql:analytics",
    ])
    .unwrap();
    assert_eq!(start.fetch, vec!["https+docs.example.com".to_owned()]);
    assert_eq!(start.database_profiles, vec!["analytics".to_owned()]);
}

#[test]
fn budgets_fold_onto_the_job_limits() {
    let (_, options) = lowered(&[
        "run",
        "g",
        "--allow",
        "none",
        "--budget",
        "wall-clock=90",
        "--budget",
        "turns=7",
        "--budget",
        "tokens.orchestrator=5000",
    ])
    .unwrap();
    assert_eq!(options.coding_max_elapsed_seconds, Some(90));
    assert_eq!(options.coding_max_logical_model_requests, Some(7));
    assert_eq!(options.coding_max_job_tokens, Some(5000));
}

#[test]
fn a_budget_with_no_job_flag_is_refused_naming_the_config_key() {
    let error = lowered(&["run", "g", "--allow", "none", "--budget", "tool-calls=3"])
        .expect_err("tool-calls has no job flag");
    assert!(
        error.contains("[limits.job]") && error.contains("tool_calls"),
        "{error}"
    );
    for bad in ["wall-clock=0", "turns=x", "nope=1", "turns"] {
        assert!(
            lowered(&["run", "g", "--allow", "none", "--budget", bad]).is_err(),
            "{bad} is refused"
        );
    }
}

#[test]
fn a_run_states_its_goal_and_scopes_or_does_not_start() {
    assert!(lowered(&["run", "g"]).unwrap_err().contains("--allow"));
    assert!(
        lowered(&["run", "--allow", "none"])
            .unwrap_err()
            .contains("goal")
    );
    assert!(
        lowered(&["run", "g", "--allow", "command:ls"])
            .unwrap_err()
            .contains("not available on runs")
    );
}

#[test]
fn the_old_run_subcommands_are_not_lowered() {
    let (command, options) = parse(&["run", "list"]);
    let (command, _, lowered) = lower(command, &options).unwrap();
    assert!(!lowered && matches!(command, Command::Run { .. }));
}
