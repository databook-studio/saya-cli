//! What a settled turn records of the messages steered into it: the answer
//! before and after kept apart, and each delivered steer with where it arrived.

use std::sync::Arc;

use saya_agent::{AgentEvent, AgentEventSink, NoopEventSink};

use super::{StreamSink, TurnStream};

async fn feed(stream: &Arc<TurnStream>, events: Vec<AgentEvent>) {
    let sink = StreamSink::new(Arc::new(NoopEventSink), Arc::clone(stream));
    for event in events {
        sink.emit(event).await;
    }
}

fn text(text: &str) -> AgentEvent {
    AgentEvent::AssistantText {
        text: text.to_owned(),
    }
}

#[tokio::test]
async fn a_delivered_steer_is_recorded_between_two_separate_answers() {
    let stream = Arc::new(TurnStream::default());
    stream.note_steer("Also answer in French.");
    feed(
        &stream,
        vec![
            text("It passes."),
            AgentEvent::Steered { count: 1 },
            text("Il passe."),
        ],
    )
    .await;
    let record = stream.take();
    assert_eq!(record.answer, "It passes.\n\nIl passe.");
    assert_eq!(record.steers.len(), 1);
    assert_eq!(record.steers[0].text, "Also answer in French.");
    assert_eq!(record.steers[0].after, "It passes.".len());
}

#[tokio::test]
async fn a_steer_the_loop_never_delivered_is_not_recorded_or_carried_over() {
    let stream = Arc::new(TurnStream::default());
    stream.note_steer("never delivered");
    feed(&stream, vec![text("done")]).await;
    let record = stream.take();
    assert_eq!(record.answer, "done");
    assert!(record.steers.is_empty());
    feed(
        &stream,
        vec![text("next"), AgentEvent::Steered { count: 1 }],
    )
    .await;
    assert!(
        stream.take().steers.is_empty(),
        "no stale text is attributed"
    );
}

#[tokio::test]
async fn two_steers_delivered_together_keep_their_order() {
    let stream = Arc::new(TurnStream::default());
    stream.note_steer("a");
    stream.note_steer("b");
    feed(
        &stream,
        vec![text("x"), AgentEvent::Steered { count: 2 }, text("y")],
    )
    .await;
    let record = stream.take();
    let words: Vec<_> = record.steers.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(words, ["a", "b"]);
    assert_eq!(record.answer, "x\n\ny");
}

#[tokio::test]
async fn a_steer_before_any_text_adds_no_blank_lead() {
    let stream = Arc::new(TurnStream::default());
    stream.note_steer("go");
    feed(
        &stream,
        vec![AgentEvent::Steered { count: 1 }, text("answer")],
    )
    .await;
    let record = stream.take();
    assert_eq!(record.answer, "answer");
    assert_eq!(record.steers[0].after, 0);
}

fn requested() -> AgentEvent {
    AgentEvent::ToolRequested {
        name: String::from("run_tests"),
        arguments: serde_json::Value::Null,
        effect: None,
        caller: None,
    }
}

#[tokio::test]
async fn text_after_a_tool_call_is_a_new_paragraph_in_the_record() {
    let stream = Arc::new(TurnStream::default());
    feed(
        &stream,
        vec![text("I will fix it."), requested(), text("I fixed it.")],
    )
    .await;
    assert_eq!(stream.take().answer, "I will fix it.\n\nI fixed it.");
}

#[tokio::test]
async fn a_tool_call_with_no_text_after_it_leaves_no_trailing_break() {
    let stream = Arc::new(TurnStream::default());
    feed(&stream, vec![text("I will fix it."), requested()]).await;
    assert_eq!(stream.take().answer, "I will fix it.");
    feed(&stream, vec![requested(), text("first words")]).await;
    assert_eq!(stream.take().answer, "first words");
}
