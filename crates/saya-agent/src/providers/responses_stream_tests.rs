use super::*;
use crate::{MAX_STREAM_BYTES, TokenUsage};

const TEXT_ONLY: &str = include_str!("../../tests/fixtures/responses/text_only.sse");
const REASONING_CALL: &str =
    include_str!("../../tests/fixtures/responses/reasoning_then_tool_call.sse");
const PARALLEL: &str = include_str!("../../tests/fixtures/responses/parallel_tool_calls.sse");
const DONE_WINS: &str = include_str!("../../tests/fixtures/responses/arguments_done_wins.sse");
const USAGE_CACHED: &str = include_str!("../../tests/fixtures/responses/usage_cached.sse");
const INCOMPLETE: &str = include_str!("../../tests/fixtures/responses/incomplete_max_tokens.sse");
const FILTERED: &str = include_str!("../../tests/fixtures/responses/incomplete_content_filter.sse");
const FAILED: &str = include_str!("../../tests/fixtures/responses/failed_error.sse");
const ERROR_EVENT: &str = include_str!("../../tests/fixtures/responses/error_event.sse");
const REFUSAL: &str = include_str!("../../tests/fixtures/responses/refusal.sse");
const UNKNOWN: &str = include_str!("../../tests/fixtures/responses/unknown_event_types.sse");

/// Everything a fixture yields when fed `chunk` bytes at a time: the events,
/// then the terminal error if the stream failed or was truncated.
fn feed(fixture: &str, chunk: usize) -> (Vec<ProviderEvent>, Option<ProviderError>) {
    let mut state = State::default();
    let mut events = Vec::new();
    for piece in fixture.as_bytes().chunks(chunk) {
        if let Err(error) = state.push(piece) {
            events.extend(state.pending.drain(..));
            return (events, Some(error));
        }
        events.extend(state.pending.drain(..));
    }
    (events, state.deferred.take())
}

fn whole(fixture: &str) -> (Vec<ProviderEvent>, Option<ProviderError>) {
    feed(fixture, fixture.len())
}

fn text(value: &str) -> ProviderEvent {
    ProviderEvent::TextDelta(value.into())
}

fn call(id: &str, name: &str, arguments: serde_json::Value) -> crate::ToolCall {
    crate::ToolCall {
        id: id.into(),
        name: name.into(),
        arguments,
    }
}

#[test]
fn text_only_yields_text_usage_and_done() {
    let (events, error) = whole(TEXT_ONLY);
    assert!(error.is_none());
    assert_eq!(
        events,
        vec![
            text("Hel"),
            text("lo"),
            ProviderEvent::Usage(TokenUsage::new(12, 5)),
            ProviderEvent::Done
        ]
    );
}

#[test]
fn reasoning_then_a_tool_call_carries_one_signature_and_the_call() {
    let (events, error) = whole(REASONING_CALL);
    assert!(error.is_none());
    let usage = TokenUsage {
        cached_input_tokens: Some(0),
        reasoning_tokens: Some(20),
        ..TokenUsage::new(40, 30)
    };
    assert_eq!(
        events,
        vec![
            ProviderEvent::ReasoningDelta("Check ".into()),
            ProviderEvent::ReasoningDelta("orders.".into()),
            ProviderEvent::Usage(usage),
            ProviderEvent::ReasoningSignature(
                r#"[{"i":"rs_test_1","e":"ENC_TEST_PLACEHOLDER"}]"#.into()
            ),
            ProviderEvent::ToolCalls(vec![call(
                "call_test_1",
                "schema_discovery",
                serde_json::json!({"table": "orders"})
            )]),
            ProviderEvent::Done
        ]
    );
}

#[test]
fn parallel_calls_arrive_in_output_order_with_interleaved_arguments() {
    let (events, error) = whole(PARALLEL);
    assert!(error.is_none());
    assert_eq!(
        events[events.len() - 2],
        ProviderEvent::ToolCalls(vec![
            call(
                "call_test_a",
                "schema_discovery",
                serde_json::json!({"table": "a"})
            ),
            call(
                "call_test_b",
                "list_tables",
                serde_json::json!({"schema": "public"})
            ),
        ])
    );
    assert_eq!(events.last(), Some(&ProviderEvent::Done));
}

#[test]
fn the_final_arguments_win_over_the_streamed_fragments() {
    let (events, error) = whole(DONE_WINS);
    assert!(error.is_none());
    assert!(events.contains(&ProviderEvent::ToolCalls(vec![call(
        "call_test_1",
        "schema_discovery",
        serde_json::json!({"table": "orders"})
    )])));
}

#[test]
fn cached_and_reasoning_tokens_flow_and_cache_writes_stay_unknown() {
    let (events, _) = whole(USAGE_CACHED);
    let usage = TokenUsage {
        cached_input_tokens: Some(1024),
        reasoning_tokens: Some(7),
        ..TokenUsage::new(2048, 9)
    };
    assert!(events.contains(&ProviderEvent::Usage(usage)));
    assert_eq!(usage.cache_creation_input_tokens, None);
}

#[test]
fn a_refusal_is_text() {
    let (events, error) = whole(REFUSAL);
    assert!(error.is_none());
    assert_eq!(events[..2], [text("I cannot "), text("help.")]);
    assert_eq!(events.last(), Some(&ProviderEvent::Done));
}

#[test]
fn unknown_event_types_and_comments_are_ignored() {
    let (events, error) = whole(UNKNOWN);
    assert!(error.is_none());
    assert_eq!(
        events,
        vec![
            text("fine"),
            ProviderEvent::Usage(TokenUsage::new(12, 5)),
            ProviderEvent::Done
        ]
    );
}

#[test]
fn max_output_tokens_is_a_typed_truncation_carrying_the_partial_text() {
    let (events, error) = whole(INCOMPLETE);
    assert_eq!(
        events,
        vec![text("part"), ProviderEvent::Usage(TokenUsage::new(10, 4))]
    );
    match error {
        Some(ProviderError::OutputTruncated { partial_text, .. }) => {
            assert_eq!(partial_text, "part");
        }
        other => panic!("expected a truncation, got {other:?}"),
    }
}

#[test]
fn a_content_filter_stop_is_a_typed_error_not_a_truncation() {
    let (events, error) = whole(FILTERED);
    assert_eq!(events, vec![text("par")]);
    assert!(
        matches!(error, Some(ProviderError::Request(message)) if message.contains("content filter"))
    );
}

#[test]
fn a_failed_response_and_an_error_event_are_value_free_errors() {
    for fixture in [FAILED, ERROR_EVENT] {
        let (events, error) = whole(fixture);
        assert!(events.is_empty());
        let error = error.expect("a failure is an error");
        assert!(
            !error.to_string().contains("PROVIDER_ERROR_TEXT"),
            "{error}"
        );
        assert!(matches!(error, ProviderError::Request(_)), "{error:?}");
    }
}

#[test]
fn every_fixture_is_identical_split_at_any_byte_and_with_crlf_frames() {
    for fixture in [
        TEXT_ONLY,
        REASONING_CALL,
        PARALLEL,
        DONE_WINS,
        REFUSAL,
        UNKNOWN,
        INCOMPLETE,
    ] {
        // A Windows checkout may hold the fixture with CRLF line ends already.
        let fixture = &fixture.replace("\r\n", "\n");
        let expected = whole(fixture);
        let crlf = fixture.replace('\n', "\r\n");
        for chunk in [1, 2, 3, 7, 64] {
            let split = feed(fixture, chunk);
            assert_eq!(split.0, expected.0, "chunk {chunk}");
            assert_eq!(format!("{:?}", split.1), format!("{:?}", expected.1));
            let split = feed(&crlf, chunk);
            assert_eq!(split.0, expected.0, "crlf chunk {chunk}");
        }
    }
}

fn frame(json: serde_json::Value) -> String {
    format!("data: {json}\n\n")
}

#[test]
fn an_encrypted_blob_over_the_replay_bound_yields_no_signature_but_the_turn_succeeds() {
    let big = "A".repeat(crate::MAX_REPLAYED_REASONING_BYTES);
    let stream = [
        frame(serde_json::json!({"type":"response.reasoning_summary_text.delta","output_index":0,"delta":"why"})),
        frame(serde_json::json!({"type":"response.output_item.done","output_index":0,
            "item":{"type":"reasoning","id":"rs_test_big","encrypted_content":big}})),
        frame(serde_json::json!({"type":"response.output_text.delta","output_index":1,"delta":"hi"})),
        frame(serde_json::json!({"type":"response.completed","response":{"usage":{"input_tokens":1,"output_tokens":1}}})),
    ]
    .concat();
    let (events, error) = whole(&stream);
    assert!(error.is_none());
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, ProviderEvent::ReasoningSignature(_))),
        "an over-bound blob is dropped, never sent on"
    );
    assert_eq!(events.last(), Some(&ProviderEvent::Done));
}

#[test]
fn a_completed_response_with_no_output_is_invalid() {
    let stream = frame(serde_json::json!({"type":"response.completed","response":{}}));
    assert!(matches!(
        whole(&stream).1,
        Some(ProviderError::InvalidResponse)
    ));
}

#[test]
fn malformed_json_is_invalid() {
    assert!(matches!(
        whole("data: {not json}\n\n").1,
        Some(ProviderError::InvalidResponse)
    ));
}

#[test]
fn a_tool_call_without_a_start_is_invalid() {
    let stream = frame(
        serde_json::json!({"type":"response.function_call_arguments.delta","output_index":3,"delta":"{}"}),
    );
    assert!(matches!(
        whole(&stream).1,
        Some(ProviderError::InvalidResponse)
    ));
}

#[path = "responses_stream_bounds_tests.rs"]
mod bounds;
