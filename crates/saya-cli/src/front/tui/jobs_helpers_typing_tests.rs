//! A background helper's card (a writing helper's included) never captures the
//! keys the operator types: it is held while the composer has text, opens only
//! when the composer is empty, and opens without the keyboard, so a key typed
//! while no card was on screen is never an answer to one that opens later.

use ratatui::crossterm::event::KeyCode;

use super::jobs_fixture::{card, model, press};
use super::model::Model;
use super::msg::{Cmd, Msg};
use super::update::update;
use crate::chat::{ChatEvent, Checkout, Question};

fn writer_ask(id: u64) -> Msg {
    Msg::Chat(ChatEvent::Question(Question {
        id,
        caller: String::from("helper-1: run a shell command"),
        facts: String::from("in: .\n$ ls"),
        background: Some(String::from("helper-1")),
        checkout: Some(Checkout {
            owner: String::from("helper-1"),
            path: String::from("/state/worktrees/work-28c5"),
        }),
        ..Default::default()
    }))
}

fn type_word(model: &mut Model, word: &str) -> Vec<Cmd> {
    let mut all = Vec::new();
    for character in word.chars() {
        all.extend(update(model, press(KeyCode::Char(character))));
    }
    all
}

#[test]
fn a_card_that_opens_right_after_an_answer_does_not_take_the_next_keys() {
    let mut model = model();
    update(&mut model, card(1));
    update(&mut model, writer_ask(5));
    assert_eq!(model.approvals_waiting(), 1, "held behind the open card");
    let cmds = update(&mut model, press(KeyCode::Char('y')));
    assert_eq!(
        cmds,
        vec![Cmd::Answer(1, crate::agent::tools::consent::Answer::Once)]
    );
    assert_eq!(
        model.card().map(|card| card.id),
        Some(5),
        "it opens at once"
    );
    assert!(!model.panel_focused(), "but never holding the keyboard");
    // The operator goes on typing: `/work` and the letters that would answer.
    let cmds = type_word(&mut model, "/work ynsdp");
    assert!(cmds.is_empty(), "no key answered the card: {cmds:?}");
    assert_eq!(model.composer(), "/work ynsdp");
    assert_eq!(model.card().map(|card| card.id), Some(5));
}

#[test]
fn a_writers_ask_is_held_while_the_composer_has_text_and_opens_when_empty() {
    let mut model = model();
    type_word(&mut model, "hi");
    update(&mut model, writer_ask(5));
    assert!(model.card().is_none(), "held while typing");
    assert_eq!(model.approvals_waiting(), 1);
    update(&mut model, press(KeyCode::Backspace));
    assert!(model.card().is_none(), "still one character");
    update(&mut model, press(KeyCode::Backspace));
    assert_eq!(model.card().map(|card| card.id), Some(5));
    assert!(!model.panel_focused(), "and opens without the keyboard");
}

#[test]
fn answering_a_card_while_the_composer_has_text_opens_no_queued_background_ask() {
    let mut model = model();
    update(&mut model, card(1));
    update(&mut model, press(KeyCode::Tab));
    type_word(&mut model, "x");
    update(&mut model, writer_ask(5));
    update(&mut model, press(KeyCode::Tab));
    let cmds = update(&mut model, press(KeyCode::Char('y')));
    assert_eq!(cmds.len(), 1, "{cmds:?}");
    assert!(model.card().is_none(), "the draft is the operator's");
    assert_eq!(model.composer(), "x");
    assert_eq!(model.approvals_waiting(), 1);
}

#[test]
fn a_background_ask_that_comes_as_a_jobs_ask_is_held_like_any_other() {
    let mut model = model();
    type_word(&mut model, "typing");
    let ask = Question {
        id: 9,
        caller: String::from("helper-1: change a workspace file"),
        facts: String::from("path: a.txt"),
        background: Some(String::from("helper-1")),
        ..Default::default()
    };
    model.ask(ask);
    assert!(model.card().is_none());
    assert_eq!(model.approvals_waiting(), 1);
}
