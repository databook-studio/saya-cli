//! How a ConverseStream response ends: stop reasons, exceptions, malformed
//! input and the bounds on what one response may carry.

use super::{
    bedrock_events_tests::{metadata, run, state, stop, text},
    bedrock_frame_fixture::{event, exception},
};
use crate::{MAX_STREAM_EVENTS, ProviderError, ProviderEvent};
use serde_json::json;

#[test]
fn other_stop_reasons_end_normally_or_fail_without_echoing_the_server() {
    for reason in ["end_turn", "stop_sequence", "tool_use"] {
        assert_eq!(run(&[stop(reason)]).1, Ok(()), "{reason}");
    }
    for reason in [
        "guardrail_intervened",
        "content_filtered",
        "model_context_window_exceeded",
    ] {
        let (_, outcome) = run(&[
            stop(reason),
            metadata(json!({"inputTokens": 1, "outputTokens": 0})),
        ]);
        assert!(
            matches!(outcome, Err(ProviderError::Request(_))),
            "{reason}"
        );
    }
    let (_, outcome) = run(&[stop("attacker-controlled-text")]);
    let Err(ProviderError::Request(message)) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(!message.contains("attacker"), "{message}");
}

#[test]
fn a_body_that_ends_after_the_stop_without_metadata_still_finishes() {
    let (events, outcome) = run(&[text(0, "hi"), stop("end_turn")]);
    assert_eq!(outcome, Ok(()));
    assert_eq!(events.last(), Some(&ProviderEvent::Done));
    assert!(!events.iter().any(|e| matches!(e, ProviderEvent::Usage(_))));
}

#[test]
fn a_body_that_ends_before_the_stop_is_stream_ended() {
    assert_eq!(run(&[text(0, "hi")]).1, Err(ProviderError::StreamEnded));
    let mut state = state();
    let wire = stop("end_turn");
    state.push(&wire[..wire.len() - 1]).unwrap();
    assert_eq!(
        state.end(),
        Err(ProviderError::InvalidResponse),
        "a cut frame"
    );
}

#[test]
fn exception_frames_become_typed_errors_and_never_echo_the_message() {
    let body = r#"{"message":"account 123456789012 is throttled"}"#;
    for kind in [
        "throttlingException",
        "serviceUnavailableException",
        "internalServerException",
        "modelTimeoutException",
        "modelStreamErrorException",
    ] {
        let (_, outcome) = run(&[exception(kind, body)]);
        let Err(ProviderError::Unavailable(message)) = outcome else {
            panic!("{kind}: {outcome:?}");
        };
        assert!(
            message.contains(kind) && !message.contains("123456789012"),
            "{message}"
        );
    }
    let (_, outcome) = run(&[exception("validationException", body)]);
    let Err(ProviderError::Request(message)) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(message.contains("validationException") && !message.contains("123456789012"));
    let (_, outcome) = run(&[exception("weirdThing\u{1b}[31m", body)]);
    let Err(ProviderError::Request(message)) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(
        !message.contains('\u{1b}') && !message.contains("weirdThing"),
        "{message:?}"
    );
}

#[test]
fn malformed_payloads_and_unknown_events_are_handled_without_panicking() {
    assert_eq!(
        run(&[event("contentBlockDelta", "{not json")]).1,
        Err(ProviderError::InvalidResponse)
    );
    assert_eq!(
        run(&[event("contentBlockDelta", r#"{"delta":{"text":"x"}}"#)]).1,
        Err(ProviderError::InvalidResponse),
        "a delta needs its block index"
    );
    let (events, outcome) = run(&[event("somethingNew", "{}"), stop("end_turn")]);
    assert_eq!((events, outcome), (vec![ProviderEvent::Done], Ok(())));
}

#[test]
fn byte_at_a_time_delivery_yields_the_same_events() {
    let frames = [
        text(0, "he"),
        text(0, "llo"),
        stop("end_turn"),
        metadata(json!({"inputTokens": 2, "outputTokens": 2})),
    ];
    let (whole, _) = run(&frames);
    let mut state = state();
    for byte in frames.concat() {
        state.push(&[byte]).unwrap();
    }
    state.end().unwrap();
    assert_eq!(state.pending.into_iter().collect::<Vec<_>>(), whole);
}

#[test]
fn text_over_the_response_budget_is_refused() {
    let chunk = "x".repeat(512 * 1024);
    let frames: Vec<Vec<u8>> = (0..5).map(|_| text(0, &chunk)).collect();
    let (_, outcome) = run(&frames);
    assert_eq!(
        outcome,
        Err(ProviderError::Request(
            "provider stream exceeded size limit".into()
        ))
    );
}

#[test]
fn more_tool_blocks_than_the_cap_are_refused() {
    let frames: Vec<Vec<u8>> = (0..=crate::MAX_TOOL_CALLS_PER_RESPONSE)
        .map(|index| {
            event(
                "contentBlockStart",
                &json!({"contentBlockIndex": index,
                    "start": {"toolUse": {"toolUseId": format!("t{index}"), "name": "n"}}})
                .to_string(),
            )
        })
        .collect();
    assert_eq!(run(&frames).1, Err(ProviderError::ToolCollectionLimit));
}

#[test]
fn frames_beyond_the_item_limit_are_refused_with_known_usage() {
    let tick = event("contentBlockStop", r#"{"contentBlockIndex":0}"#);
    let mut state = state();
    let mut outcome = Ok(());
    for _ in 0..=MAX_STREAM_EVENTS {
        outcome = state.push(&tick);
        if outcome.is_err() {
            break;
        }
    }
    assert_eq!(outcome, Err(ProviderError::StreamItemLimit { usage: None }));
}
