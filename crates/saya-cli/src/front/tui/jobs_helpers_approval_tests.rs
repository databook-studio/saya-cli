//! A background helper's ask never opens a card while the operator is typing:
//! it waits, rings once, is counted for the status row, and appears at the next
//! empty-composer moment or through `a` in the panel.

use ratatui::crossterm::event::KeyCode;

use super::jobs_fixture::{card, ctrl_j, model, press};
use super::msg::{Cmd, Msg};
use super::update::update;
use super::view::jobs::State;
use super::view::jobs_fixture::helper_running;
use crate::agent::tools::consent::Answer;
use crate::chat::{ChatEvent, Question};

fn background_ask(id: u64) -> Msg {
    Msg::Chat(ChatEvent::Question(Question {
        id,
        caller: String::from("helper-2: run a shell command"),
        facts: String::from("$ ls"),
        background: Some(String::from("helper-2")),
        ..Default::default()
    }))
}

fn with_helper() -> super::model::Model {
    let mut model = model();
    update(
        &mut model,
        Msg::Worker(super::msg::Worker {
            job: Some(super::jobs::JobReport::Helpers(vec![helper_running()])),
            ..Default::default()
        }),
    );
    model
}

#[test]
fn an_ask_mid_typing_queues_rings_once_and_opens_no_card() {
    let mut model = with_helper();
    model.insert("half a sentence");
    let cmds = update(&mut model, background_ask(5));
    assert_eq!(cmds, vec![Cmd::Bell], "one bell");
    assert!(
        model.card().is_none(),
        "the card does not steal the keyboard"
    );
    assert_eq!(model.approvals_waiting(), 1);
    assert_eq!(model.composer(), "half a sentence", "nothing typed is lost");
}

#[test]
fn the_card_appears_at_the_next_empty_composer_without_a_second_bell() {
    let mut model = with_helper();
    model.insert("a");
    update(&mut model, background_ask(5));
    let cmds = update(&mut model, press(KeyCode::Backspace));
    assert!(cmds.is_empty(), "no second bell: {cmds:?}");
    assert_eq!(model.card().map(|card| card.id), Some(5));
    assert_eq!(model.approvals_waiting(), 0);
}

#[test]
fn an_ask_on_an_empty_composer_takes_the_card_at_once_and_rings() {
    let mut model = with_helper();
    let cmds = update(&mut model, background_ask(5));
    assert_eq!(cmds, vec![Cmd::Bell]);
    assert_eq!(model.card().map(|card| card.id), Some(5));
}

#[test]
fn an_ask_behind_an_open_card_waits_and_follows_it_once_answered() {
    let mut model = with_helper();
    update(&mut model, card(1));
    let cmds = update(&mut model, background_ask(5));
    assert_eq!(cmds, vec![Cmd::Bell]);
    assert_eq!(model.approvals_waiting(), 1);
    let cmds = update(&mut model, press(KeyCode::Char('y')));
    assert_eq!(cmds, vec![Cmd::Answer(1, Answer::Once)]);
    assert_eq!(model.card().map(|card| card.id), Some(5));
}

#[test]
fn the_helpers_row_says_it_waits_and_names_the_call() {
    let mut model = with_helper();
    model.insert("x");
    update(&mut model, background_ask(5));
    let row = model
        .jobs()
        .rows
        .iter()
        .find(|row| row.id == "helper-2")
        .unwrap();
    assert_eq!(row.state, State::Paused);
    assert_eq!(row.call, Some(5));
}

#[test]
fn a_in_the_panel_opens_the_waiting_card_even_while_typing() {
    let mut model = with_helper();
    model.insert("keep this");
    update(&mut model, background_ask(5));
    update(&mut model, ctrl_j());
    // fix-flaky, docs-pass, bump-deps, then the waiting helper (paused group).
    while model.jobs().selected_row().map(|row| row.id.as_str()) != Some("helper-2") {
        update(&mut model, press(KeyCode::Down));
    }
    let cmds = update(&mut model, press(KeyCode::Char('a')));
    assert!(cmds.is_empty(), "{cmds:?}");
    assert_eq!(model.card().map(|card| card.id), Some(5));
    assert!(!model.jobs_open(), "the card is what is looked at now");
    assert_eq!(model.composer(), "keep this");
    assert_eq!(model.approvals_waiting(), 0);
}
