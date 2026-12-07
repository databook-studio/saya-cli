//! `/init` on the full-screen surface: the shared operation's prompt becomes a
//! turn the port sends, a refusal is words, and the typed line is echoed — not
//! the built-in prompt.

use super::model::Model;
use super::msg::Cmd;
use super::ops::{Asked, perform};
use super::ops_fixture::{Fixture, command};
use super::update::update;
use super::update_fixture::enter;
use crate::front::Entry;
use crate::slash::SlashCommand;
use crate::slash::init::{GUIDANCE_LEAD, PROMPT_EXISTING, PROMPT_NEW};

/// The fixture's own tree is its bound folder: `/init` there is the new-file
/// prompt, and the words typed after it close the prompt.
#[test]
fn init_asks_for_the_built_in_prompt_as_a_turn() {
    let fixture = Fixture::new("init-new");
    assert_eq!(
        perform(&fixture.deps, command("/init")),
        Asked::Send(PROMPT_NEW.to_owned())
    );
    assert_eq!(
        perform(&fixture.deps, command("/init focus on tests")),
        Asked::Send(format!("{PROMPT_NEW}{GUIDANCE_LEAD}focus on tests"))
    );
    assert_eq!(
        fixture.port.calls(),
        Vec::<&str>::new(),
        "the table sends nothing itself"
    );
}

/// An `AGENTS.md` in the bound folder switches the prompt to the improve-in-
/// place wording.
#[test]
fn init_over_an_existing_file_asks_for_the_improvement_prompt() {
    let fixture = Fixture::new("init-existing");
    let root = fixture
        .deps
        .root
        .clone()
        .expect("the fixture binds a folder");
    std::fs::write(root.join("AGENTS.md"), "# existing\n").expect("the file is written");
    assert_eq!(
        perform(&fixture.deps, command("/init")),
        Asked::Send(PROMPT_EXISTING.to_owned())
    );
}

/// No folder bound: the one-line refusal, as an error the operator reads.
#[test]
fn init_without_a_workspace_is_the_one_line_refusal() {
    let mut fixture = Fixture::new("init-none");
    fixture.deps.root = None;
    assert_eq!(
        perform(&fixture.deps, command("/init")),
        Asked::Error(crate::slash::init::NO_WORKSPACE.to_owned())
    );
}

/// Enter on `/init words` is the session's operation, not a turn: the line is
/// echoed as typed and the op is handed on — the prompt is never in the echo.
#[test]
fn the_composer_echoes_the_typed_line_and_hands_the_op_on() {
    let mut model = Model::default();
    model.insert("/init focus on tests");
    let cmds = update(&mut model, enter());
    assert_eq!(
        cmds,
        vec![Cmd::Op(SlashCommand::Init("focus on tests".into()))]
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
    assert_eq!(echoes, vec!["/init focus on tests".to_owned()]);
}
