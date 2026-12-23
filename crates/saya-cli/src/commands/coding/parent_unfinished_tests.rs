use saya_agent::{AgentEvent, AgentEventSink, NoopEventSink};

use super::Spoken;

#[tokio::test]
async fn a_retried_attempt_drops_only_its_own_words() {
    let hold = Default::default();
    let spoken = Spoken::new(&NoopEventSink, &hold);
    let text = |text: &str| AgentEvent::AssistantText { text: text.into() };
    let call = AgentEvent::ToolRequested {
        name: "read".into(),
        arguments: serde_json::Value::Null,
        effect: None,
        caller: None,
    };
    for event in [
        AgentEvent::TurnStarted,
        text("Reading first."),
        call,
        AgentEvent::TurnStarted,
        text("half an ans"),
        AgentEvent::TurnReset,
        AgentEvent::TurnStarted,
        text("The answer."),
    ] {
        spoken.emit(event).await;
    }
    assert_eq!(spoken.take(), "Reading first.\n\nThe answer.");
}
