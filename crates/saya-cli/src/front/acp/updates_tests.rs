use std::time::Duration;

use serde_json::Value;

use super::server::Out;
use super::updates::{Chunks, Kind, Stop, one_line, stop_of};
use crate::chat::{Budget, ChatOutcome};
use saya_agent::BudgetDimension;

fn texts(frames: Vec<String>) -> Vec<(String, String)> {
    frames
        .iter()
        .map(|frame| {
            let value: Value = serde_json::from_str(frame).unwrap();
            let update = &value["params"]["update"];
            (
                update["sessionUpdate"].as_str().unwrap().to_owned(),
                update["content"]["text"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn drain(queued: &mut tokio::sync::mpsc::Receiver<String>) -> Vec<String> {
    let mut frames = Vec::new();
    while let Ok(frame) = queued.try_recv() {
        frames.push(frame);
    }
    frames
}

#[tokio::test(start_paused = true)]
async fn deltas_coalesce_into_chunks_of_about_four_kib_in_order() {
    let (out, mut queued) = Out::channel(64);
    let chunks = Chunks::new(out, "s1");
    for _ in 0..3 {
        chunks.push(Kind::Message, &"a".repeat(3000)).await;
    }
    chunks.flush().await;
    let sent = texts(drain(&mut queued));
    let sizes: Vec<usize> = sent.iter().map(|(_, text)| text.len()).collect();
    assert_eq!(sizes, [6000, 3000]);
    assert!(sent.iter().all(|(kind, _)| kind == "agent_message_chunk"));
}

#[tokio::test(start_paused = true)]
async fn many_small_deltas_inside_the_wait_are_one_chunk() {
    let (out, mut queued) = Out::channel(64);
    let chunks = Chunks::new(out, "s1");
    for word in ["one ", "two ", "three"] {
        chunks.push(Kind::Message, word).await;
    }
    assert!(
        drain(&mut queued).is_empty(),
        "nothing is sent before the wait ends"
    );
    tokio::time::sleep(Duration::from_millis(30)).await;
    let sent = texts(drain(&mut queued));
    assert_eq!(
        sent,
        [("agent_message_chunk".to_owned(), "one two three".to_owned())]
    );
}

#[tokio::test(start_paused = true)]
async fn a_change_of_stream_flushes_the_earlier_text_first() {
    let (out, mut queued) = Out::channel(64);
    let chunks = Chunks::new(out, "s1");
    chunks.push(Kind::Thought, "thinking").await;
    chunks.push(Kind::Message, "answer").await;
    chunks.flush().await;
    let sent = texts(drain(&mut queued));
    assert_eq!(
        sent,
        [
            ("agent_thought_chunk".to_owned(), "thinking".to_owned()),
            ("agent_message_chunk".to_owned(), "answer".to_owned()),
        ]
    );
}

#[test]
fn a_turn_maps_to_one_stop_reason() {
    let budget = |dimension| ChatOutcome::Stopped(Budget { dimension });
    assert_eq!(
        stop_of(&ChatOutcome::Answered),
        Stop::Reason("end_turn", None)
    );
    assert_eq!(
        stop_of(&ChatOutcome::Cancelled),
        Stop::Reason("cancelled", None)
    );
    assert_eq!(
        stop_of(&budget(BudgetDimension::LogicalRequests)),
        Stop::Reason("max_turn_requests", None)
    );
    assert_eq!(
        stop_of(&budget(BudgetDimension::ElapsedTime)),
        Stop::Reason("max_turn_requests", None)
    );
    assert_eq!(
        stop_of(&budget(BudgetDimension::ReportedTokens)),
        Stop::Reason("max_tokens", None)
    );
    assert_eq!(
        stop_of(&ChatOutcome::Paused {
            message: "paused: say continue\nmore".into(),
            guard: "no_progress"
        }),
        Stop::Reason("end_turn", Some("paused: say continue".into()))
    );
}

#[test]
fn a_failure_is_one_redacted_line() {
    let failed = ChatOutcome::Failed {
        message: "boom api_key=sk-abcdef1234567890abcdef\nsecond line".into(),
    };
    let Stop::Failed(message) = stop_of(&failed) else {
        panic!("a failure answers as a failure");
    };
    assert!(!message.contains("sk-abcdef"), "{message}");
    assert!(!message.contains('\n'));
    assert!(one_line(&"x".repeat(2000)).len() <= 500);
}
