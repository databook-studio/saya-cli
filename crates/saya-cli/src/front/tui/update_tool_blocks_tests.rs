//! The model's text before a tool call and its text after it are separate
//! responses: the transcript shows two answer blocks, never one run-on line.

use super::model::Model;
use super::msg::Msg;
use super::update::update;
use super::update_fixture::{enter, turn_ended, typed};
use crate::chat::ChatEvent;
use crate::front::Entry;

fn agent(event: saya_agent::AgentEvent) -> Msg {
    Msg::Chat(ChatEvent::Agent(event))
}

fn said(text: &str) -> Msg {
    agent(saya_agent::AgentEvent::AssistantText {
        text: text.to_owned(),
    })
}

fn tool(event: fn(String) -> saya_agent::AgentEvent) -> Msg {
    agent(event("run_tests".to_owned()))
}

fn requested(name: String) -> saya_agent::AgentEvent {
    saya_agent::AgentEvent::ToolRequested {
        name,
        arguments: serde_json::Value::Null,
        effect: None,
        caller: None,
    }
}

fn completed(name: String) -> saya_agent::AgentEvent {
    saya_agent::AgentEvent::ToolCompleted {
        name,
        summary: String::from("done"),
        output: None,
        caller: None,
    }
}

fn answers(model: &Model) -> Vec<String> {
    model
        .turns()
        .last()
        .map(|turn| {
            turn.entries()
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Answer(answer) => Some(answer.text.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn running() -> Model {
    let mut model = Model::default();
    typed(&mut model, "fix it");
    assert_eq!(update(&mut model, enter()).len(), 1);
    model
}

#[test]
fn text_before_and_after_a_tool_call_are_two_blocks() {
    let mut model = running();
    update(&mut model, said("I will fix c_to_f and rerun the tests."));
    update(&mut model, tool(requested));
    update(&mut model, tool(completed));
    update(&mut model, said("I fixed the formula."));
    assert_eq!(
        answers(&model),
        vec![
            "I will fix c_to_f and rerun the tests.",
            "I fixed the formula."
        ]
    );
}

#[test]
fn streamed_pieces_of_one_response_stay_one_block() {
    let mut model = running();
    update(&mut model, said("one "));
    update(&mut model, said("two"));
    update(&mut model, tool(requested));
    update(&mut model, tool(completed));
    update(&mut model, said("three "));
    update(&mut model, said("four"));
    update(&mut model, turn_ended());
    assert_eq!(answers(&model), vec!["one two", "three four"]);
}

#[test]
fn a_turn_with_text_only_after_its_tools_has_one_block() {
    let mut model = running();
    update(&mut model, tool(requested));
    update(&mut model, tool(completed));
    update(&mut model, said("done"));
    assert_eq!(answers(&model), vec!["done"]);
}
