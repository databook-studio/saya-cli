//! `/review` on the full-screen surface: the shared operation's prompt becomes a
//! turn the port runs read-only, a refusal is words, and the typed line is
//! echoed — not the built-in prompt.

use super::model::Model;
use super::msg::Cmd;
use super::ops::{Asked, perform};
use super::ops_fixture::{Fixture, command};
use super::update::update;
use super::update_fixture::enter;
use crate::front::Entry;
use crate::slash::SlashCommand;
use crate::slash::review::{GUIDANCE_LEAD, NO_WORKSPACE, NOT_GIT, PROMPT};

/// A git workspace: the review prompt, as the read-only variant of a turn, and
/// the words typed after `/review` close it.
#[test]
fn review_asks_for_the_built_in_prompt_as_a_read_only_turn() {
    let fixture = Fixture::new("review-git");
    let root = fixture.deps.root.clone().expect("a bound folder");
    std::fs::create_dir_all(root.join(".git")).expect("the marker is made");
    assert_eq!(
        perform(&fixture.deps, command("/review")),
        Asked::Review(PROMPT.to_owned())
    );
    assert_eq!(
        perform(&fixture.deps, command("/review focus on errors")),
        Asked::Review(format!("{PROMPT}{GUIDANCE_LEAD}focus on errors"))
    );
    assert_eq!(
        fixture.port.calls(),
        Vec::<&str>::new(),
        "the table sends nothing itself"
    );
}

/// No git checkout, or no folder at all: the one-line refusal, as an error.
#[test]
fn review_outside_a_git_workspace_is_the_one_line_refusal() {
    let mut fixture = Fixture::new("review-nogit");
    let root = fixture.deps.root.clone().expect("a bound folder");
    let _ = std::fs::remove_dir_all(root.join(".git"));
    assert_eq!(
        perform(&fixture.deps, command("/review")),
        Asked::Error(NOT_GIT.to_owned())
    );
    fixture.deps.root = None;
    assert_eq!(
        perform(&fixture.deps, command("/review")),
        Asked::Error(NO_WORKSPACE.to_owned())
    );
}

/// Enter on `/review words` is the session's operation, not a turn: the line is
/// echoed as typed and the op handed on — the prompt is never in the echo.
#[test]
fn the_composer_echoes_the_typed_line_and_hands_the_op_on() {
    let mut model = Model::default();
    model.insert("/review focus on errors");
    let cmds = update(&mut model, enter());
    assert_eq!(
        cmds,
        vec![Cmd::Op(SlashCommand::Review("focus on errors".into()))]
    );
    let echoes: Vec<String> = model
        .turns()
        .iter()
        .flat_map(|turn| turn.entries())
        .filter_map(|entry| match entry {
            Entry::UserMessage(message) => Some(message.text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(echoes, vec!["/review focus on errors".to_owned()]);
}
