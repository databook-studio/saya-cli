use super::{bedrock_events::State, bedrock_frame_fixture::event};
use crate::{ProviderError, ProviderEvent, TokenUsage, ToolCall};
use serde_json::json;
use std::time::Duration;

pub(super) fn state() -> State {
    State::new(Duration::from_secs(60))
}

fn delta(index: usize, body: serde_json::Value) -> Vec<u8> {
    event(
        "contentBlockDelta",
        &json!({"contentBlockIndex": index, "delta": body}).to_string(),
    )
}

pub(super) fn text(index: usize, text: &str) -> Vec<u8> {
    delta(index, json!({"text": text}))
}

pub(super) fn stop(reason: &str) -> Vec<u8> {
    event("messageStop", &json!({"stopReason": reason}).to_string())
}

pub(super) fn metadata(usage: serde_json::Value) -> Vec<u8> {
    event(
        "metadata",
        &json!({"usage": usage, "metrics": {"latencyMs": 5}}).to_string(),
    )
}

/// Feeds whole frames, then ends the body, returning the events and outcome.
pub(super) fn run(frames: &[Vec<u8>]) -> (Vec<ProviderEvent>, Result<(), ProviderError>) {
    let mut state = state();
    let mut outcome = Ok(());
    for frame in frames {
        outcome = state.push(frame);
        if outcome.is_err() {
            break;
        }
    }
    if outcome.is_ok() {
        outcome = state.end();
    }
    (state.pending.into_iter().collect(), outcome)
}

#[test]
fn a_text_answer_streams_deltas_then_usage_then_done() {
    let (events, outcome) = run(&[
        event("messageStart", r#"{"role":"assistant"}"#),
        text(0, "he"),
        text(0, "llo"),
        event("contentBlockStop", r#"{"contentBlockIndex":0}"#),
        stop("end_turn"),
        metadata(json!({"inputTokens": 10, "outputTokens": 3, "totalTokens": 13})),
    ]);
    assert_eq!(outcome, Ok(()));
    assert_eq!(
        events,
        vec![
            ProviderEvent::TextDelta("he".into()),
            ProviderEvent::TextDelta("llo".into()),
            ProviderEvent::Usage(TokenUsage::new(10, 3)),
            ProviderEvent::Done,
        ]
    );
}

#[test]
fn cache_tokens_populate_both_fields_and_count_toward_input() {
    let (events, _) = run(&[
        stop("end_turn"),
        metadata(json!({"inputTokens": 10, "outputTokens": 5,
            "cacheReadInputTokens": 90, "cacheWriteInputTokens": 7})),
    ]);
    let usage = TokenUsage::new(107, 5)
        .with_cached_input(Some(90))
        .with_cache_creation(Some(7));
    assert_eq!(events[0], ProviderEvent::Usage(usage));
}

#[test]
fn absent_cache_fields_stay_none_and_a_reported_zero_stays_some_zero() {
    let (events, _) = run(&[
        stop("end_turn"),
        metadata(json!({"inputTokens": 4, "outputTokens": 1})),
    ]);
    assert_eq!(events[0], ProviderEvent::Usage(TokenUsage::new(4, 1)));
    let (events, _) = run(&[
        stop("end_turn"),
        metadata(json!({"inputTokens": 4, "outputTokens": 1, "cacheReadInputTokens": 0})),
    ]);
    assert_eq!(
        events[0],
        ProviderEvent::Usage(TokenUsage::new(4, 1).with_cached_input(Some(0)))
    );
}

#[test]
fn a_tool_use_block_assembles_its_input_fragments_into_one_call() {
    let (events, outcome) = run(&[
        text(0, "checking"),
        event(
            "contentBlockStart",
            r#"{"contentBlockIndex":1,"start":{"toolUse":{"toolUseId":"tu_1","name":"lookup"}}}"#,
        ),
        delta(1, json!({"toolUse": {"input": "{\"q\""}})),
        delta(1, json!({"toolUse": {"input": ": \"x\"}"}})),
        event("contentBlockStop", r#"{"contentBlockIndex":1}"#),
        stop("tool_use"),
        metadata(json!({"inputTokens": 1, "outputTokens": 1})),
    ]);
    assert_eq!(outcome, Ok(()));
    let call = ToolCall {
        id: "tu_1".into(),
        name: "lookup".into(),
        arguments: json!({"q": "x"}),
    };
    assert_eq!(events[0], ProviderEvent::TextDelta("checking".into()));
    assert!(events.contains(&ProviderEvent::ToolCalls(vec![call])));
    assert_eq!(events.last(), Some(&ProviderEvent::Done));
}

#[test]
fn a_tool_use_with_no_input_deltas_has_empty_object_arguments() {
    let (events, _) = run(&[
        event(
            "contentBlockStart",
            r#"{"contentBlockIndex":0,"start":{"toolUse":{"toolUseId":"t","name":"n"}}}"#,
        ),
        stop("tool_use"),
    ]);
    let ProviderEvent::ToolCalls(calls) = &events[0] else {
        panic!("{events:?}");
    };
    assert_eq!(calls[0].arguments, json!({}));
}

#[test]
fn malformed_tool_input_is_an_invalid_response() {
    let (_, outcome) = run(&[
        event(
            "contentBlockStart",
            r#"{"contentBlockIndex":0,"start":{"toolUse":{"toolUseId":"t","name":"n"}}}"#,
        ),
        delta(0, json!({"toolUse": {"input": "{not json"}})),
        stop("tool_use"),
        metadata(json!({"inputTokens": 1, "outputTokens": 1})),
    ]);
    assert_eq!(outcome, Err(ProviderError::InvalidResponse));
}

#[test]
fn one_signed_reasoning_block_reports_its_signature_before_done() {
    let (events, _) = run(&[
        delta(0, json!({"reasoningContent": {"text": "pla"}})),
        delta(0, json!({"reasoningContent": {"text": "n"}})),
        delta(0, json!({"reasoningContent": {"signature": "sig-1"}})),
        text(1, "answer"),
        stop("end_turn"),
        metadata(json!({"inputTokens": 1, "outputTokens": 1})),
    ]);
    assert_eq!(events[0], ProviderEvent::ReasoningDelta("pla".into()));
    assert_eq!(events[1], ProviderEvent::ReasoningDelta("n".into()));
    let signature = events
        .iter()
        .position(|event| event == &ProviderEvent::ReasoningSignature("sig-1".into()))
        .expect("signature reported");
    assert_eq!(signature, events.len() - 2, "right before Done: {events:?}");
}

#[test]
fn two_reasoning_blocks_make_the_signature_ambiguous_so_none_is_reported() {
    let (events, _) = run(&[
        delta(0, json!({"reasoningContent": {"text": "a"}})),
        delta(0, json!({"reasoningContent": {"signature": "s1"}})),
        delta(2, json!({"reasoningContent": {"text": "b"}})),
        delta(2, json!({"reasoningContent": {"signature": "s2"}})),
        stop("end_turn"),
    ]);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, ProviderEvent::ReasoningSignature(_)))
    );
    // Redacted reasoning cannot be replayed and is not shown.
    let (events, _) = run(&[
        delta(0, json!({"reasoningContent": {"redactedContent": "AAAA"}})),
        stop("end_turn"),
    ]);
    assert_eq!(events, vec![ProviderEvent::Done]);
}

#[test]
fn a_max_tokens_stop_is_a_typed_truncation_after_its_usage() {
    let (events, outcome) = run(&[
        text(0, "partial"),
        stop("max_tokens"),
        metadata(json!({"inputTokens": 5, "outputTokens": 9})),
    ]);
    assert!(events.contains(&ProviderEvent::Usage(TokenUsage::new(5, 9))));
    assert!(!events.contains(&ProviderEvent::Done));
    let Err(ProviderError::OutputTruncated { partial_text, .. }) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(partial_text, "partial");
}
