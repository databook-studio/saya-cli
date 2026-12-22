//! A notice that arrives while an answer streams (a background helper
//! finishing, its result reaching the model) never splits the answer: the text
//! stays one block and the notices read after it, in the order they arrived.

use super::model::Model;
use super::msg::Msg;
use super::update::update;
use super::update_fixture::{enter, typed};
use crate::chat::ChatEvent;
use crate::front::Entry;

fn said(text: &str) -> Msg {
    Msg::Chat(ChatEvent::Agent(saya_agent::AgentEvent::AssistantText {
        text: text.to_owned(),
    }))
}

fn notice(message: &str) -> Msg {
    Msg::Chat(ChatEvent::Notice {
        message: message.to_owned(),
    })
}

fn blocks(model: &Model) -> Vec<String> {
    model
        .turns()
        .last()
        .map(|turn| {
            turn.entries()
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Answer(answer) => Some(format!("answer: {}", answer.text)),
                    Entry::Notice(notice) => Some(format!("note: {}", notice.message)),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn notices_between_two_deltas_read_after_the_one_answer_block() {
    let mut model = Model::default();
    typed(&mut model, "fix it");
    assert_eq!(update(&mut model, enter()).len(), 1);
    update(&mut model, said("I am ready to fix it by changing "));
    update(
        &mut model,
        notice("helper-1 finished (explore, 4s) \u{2014} result queued"),
    );
    update(
        &mut model,
        Msg::Chat(ChatEvent::Agent(
            saya_agent::AgentEvent::BackgroundDelivered { count: 1 },
        )),
    );
    update(&mut model, said("the return statement to return a + b."));
    assert_eq!(
        blocks(&model),
        vec![
            "answer: I am ready to fix it by changing the return statement to return a + b.",
            "note: helper-1 finished (explore, 4s) \u{2014} result queued",
            "note: \u{21b3} sent 1 background helper result to the model",
        ]
    );
}

#[test]
fn a_notice_with_no_answer_streaming_appears_at_once() {
    let mut model = Model::default();
    typed(&mut model, "fix it");
    assert_eq!(update(&mut model, enter()).len(), 1);
    update(&mut model, notice("helper-1 finished"));
    assert_eq!(blocks(&model), vec!["note: helper-1 finished"]);
}

#[test]
fn a_workers_message_to_the_lead_reads_as_one_notice_line() {
    let mut model = Model::default();
    typed(&mut model, "fix it");
    assert_eq!(update(&mut model, enter()).len(), 1);
    update(&mut model, notice("scout sent you a message"));
    assert_eq!(blocks(&model), vec!["note: scout sent you a message"]);
}
