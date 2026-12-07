//! A steered turn reads as two answers: the text before the steer, the
//! `↳ steered:` line, then the text after it — three blocks in that order.

use super::model::Model;
use super::msg::Msg;
use super::update::update;
use super::update_fixture::{ctrl_t, enter, steered, turn_ended, typed};
use crate::chat::ChatEvent;
use crate::front::Entry;

fn said(text: &str) -> Msg {
    Msg::Chat(ChatEvent::Agent(saya_agent::AgentEvent::AssistantText {
        text: text.to_owned(),
    }))
}

/// What each block of the turn says, in reading order, tagged by kind.
fn blocks(model: &Model) -> Vec<String> {
    model
        .turns()
        .last()
        .map(|turn| {
            turn.entries()
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Answer(answer) => Some(format!("answer: {}", answer.text)),
                    Entry::Steered(notice) => Some(format!("steer: {}", notice.message)),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn running() -> Model {
    let mut model = Model::default();
    typed(&mut model, "does the test pass?");
    assert_eq!(update(&mut model, enter()).len(), 1);
    model
}

#[test]
fn the_answer_after_a_steer_is_its_own_block_below_the_steer_line() {
    let mut model = running();
    update(&mut model, said("It passes."));
    typed(&mut model, "Also answer in French.");
    update(&mut model, ctrl_t());
    update(&mut model, steered(1));
    update(&mut model, said("Il passe."));
    assert_eq!(
        blocks(&model),
        vec![
            "answer: It passes.",
            "steer: ↳ steered: Also answer in French.",
            "answer: Il passe.",
        ]
    );
}

#[test]
fn text_streamed_after_a_steer_never_joins_the_text_before_it() {
    let mut model = running();
    update(&mut model, said("one "));
    update(&mut model, said("two"));
    typed(&mut model, "steer");
    update(&mut model, ctrl_t());
    update(&mut model, steered(1));
    update(&mut model, said("three "));
    update(&mut model, said("four"));
    let shown = blocks(&model);
    assert_eq!(shown.first().map(String::as_str), Some("answer: one two"));
    assert_eq!(shown.last().map(String::as_str), Some("answer: three four"));
}

#[test]
fn a_turn_without_a_steer_keeps_one_answer() {
    let mut model = running();
    update(&mut model, said("one "));
    update(&mut model, said("two"));
    update(&mut model, turn_ended());
    assert_eq!(blocks(&model), vec!["answer: one two"]);
}
