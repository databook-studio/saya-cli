//! `!command` on the composer: the line is the operator's own command, not a
//! turn. It is echoed, handed to the run's shell and starts no turn; `!` alone
//! hints, `\!` sends the rest as a message, Plan mode refuses, and a command
//! typed behind a running turn queues like any message.

use saya_agent::PermissionMode;

use super::model::Model;
use super::msg::{Cmd, Msg, Worker};
use super::update::update;
use super::update_fixture::{enter, turn_ended, typed};
use crate::chat::bang::{End, HINT, PLAN_REFUSAL, Ran};
use crate::front::Entry;

fn submit(model: &mut Model, line: &str) -> Vec<Cmd> {
    // `!` is typed into an empty composer like any character; the line is set
    // whole, as the slash tests set theirs.
    model.insert(line);
    update(model, enter())
}

fn echoed(model: &Model) -> Vec<String> {
    model
        .turns()
        .iter()
        .flat_map(|turn| turn.entries())
        .filter_map(|entry| match entry {
            Entry::UserMessage(message) => Some(message.text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_bang_line_is_one_command_and_never_a_turn() {
    let mut model = Model::default();
    let cmds = submit(&mut model, "  !git status ");
    assert_eq!(cmds, vec![Cmd::Bang("git status".to_owned())]);
    assert!(!model.is_busy(), "a command is not a turn in flight");
    assert_eq!(
        echoed(&model),
        vec!["!git status".to_owned()],
        "the line is echoed as typed"
    );
}

#[test]
fn a_bare_bang_says_the_hint_and_runs_nothing() {
    let mut model = Model::default();
    assert!(submit(&mut model, "!   ").is_empty());
    assert_eq!(model.toast(), Some(HINT));
    assert!(!model.is_busy());
}

#[test]
fn an_escaped_bang_is_a_message_that_starts_with_a_bang() {
    let mut model = Model::default();
    let cmds = submit(&mut model, "\\!important: read this");
    assert_eq!(cmds, vec![Cmd::Send("!important: read this".to_owned())]);
    assert!(model.is_busy(), "it is a turn");
    assert_eq!(echoed(&model), vec!["!important: read this".to_owned()]);
}

#[test]
fn plan_mode_refuses_and_hands_nothing_to_the_shell() {
    let mut model = Model::default();
    model.set_mode(PermissionMode::Plan);
    let cmds = submit(&mut model, "!ls");
    assert!(cmds.is_empty(), "Plan runs no command: {cmds:?}");
    assert_eq!(model.toast(), Some(PLAN_REFUSAL));
}

#[test]
fn a_bang_typed_behind_a_running_turn_queues_and_runs_when_the_turn_ends() {
    let mut model = Model::default();
    typed(&mut model, "first");
    assert_eq!(
        update(&mut model, enter()),
        vec![Cmd::Send("first".to_owned())]
    );

    let while_busy = submit(&mut model, "!git status");
    assert!(
        while_busy.is_empty(),
        "no `!` handling inside a running turn: {while_busy:?}"
    );
    assert_eq!(model.queued(), Some("!git status"));

    let ended = update(&mut model, turn_ended());
    assert_eq!(ended, vec![Cmd::Bang("git status".to_owned())]);
    assert!(!model.is_busy(), "the queued command starts no turn");
}

#[test]
fn the_command_s_block_lands_in_the_transcript_with_its_output() {
    let mut model = Model::default();
    submit(&mut model, "!git status");
    let ran = Ran {
        command: "git status".to_owned(),
        end: End::Exited(0),
        output: Some("nothing to commit".to_owned()),
    };
    update(
        &mut model,
        Msg::Worker(Worker {
            direct: Some(super::direct::DirectOutcome::Shell(ran)),
            ..Worker::default()
        }),
    );
    let steps: Vec<_> = model
        .turns()
        .iter()
        .flat_map(|turn| turn.entries())
        .filter_map(Entry::activity)
        .flat_map(|activity| activity.steps.clone())
        .collect();
    assert_eq!(steps.len(), 1, "one step: {steps:?}");
    assert_eq!(steps[0].tool, "shell");
    assert_eq!(steps[0].arguments["command"], "git status");
    assert_eq!(steps[0].output.as_deref(), Some("nothing to commit"));
}
