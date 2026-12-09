//! Reasoning replay in the request body.

use super::*;

fn signed(text: &str, calls: Vec<ToolCall>, signature: &str) -> ChatMessage {
    assistant_with_calls(text, calls)
        .with_reasoning_trace(Some("summary".into()), Some(signature.into()))
}

const SIG: &str = r#"[{"i":"rs_test_1","e":"ENC_TEST_PLACEHOLDER"}]"#;

#[test]
fn replayed_reasoning_sits_immediately_before_its_turns_items() {
    let body = body_of(request(
        "gpt-5",
        vec![
            ChatMessage::text("user", "q"),
            signed("text", vec![call("c1")], SIG),
        ],
    ));
    let input = body["input"].as_array().unwrap();
    assert_eq!(
        input[1],
        json!({"type": "reasoning", "id": "rs_test_1", "summary": [],
               "encrypted_content": "ENC_TEST_PLACEHOLDER"})
    );
    assert_eq!(input[2]["type"], "message");
    assert_eq!(input[3]["type"], "function_call");
}

#[test]
fn a_reasoning_item_with_nothing_after_it_is_not_sent() {
    let body = body_of(request(
        "gpt-5",
        vec![ChatMessage::text("user", "q"), signed("", vec![], SIG)],
    ));
    let kinds: Vec<_> = body["input"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["type"].clone())
        .collect();
    assert_eq!(kinds, [json!("message")]);
}

#[test]
fn another_routes_signature_is_omitted_never_sent_raw() {
    for signature in ["EqMBCkgIARABGAIiQMZ3foreign==", r#"{"i":"rs_1","e":"x"}"#] {
        let body = body_of(request(
            "gpt-5",
            vec![
                ChatMessage::text("user", "q"),
                signed("text", vec![], signature),
            ],
        ));
        let text = body["input"].to_string();
        assert!(!text.contains("\"reasoning\""), "{signature}");
        assert!(!text.contains("EqMBCkgI"));
        assert_eq!(body["input"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn only_an_assistant_turn_replays_reasoning() {
    let mut user = ChatMessage::text("user", "q");
    user.reasoning = Some("s".into());
    user.reasoning_signature = Some(SIG.into());
    let body = body_of(request("gpt-5", vec![user]));
    assert!(!body.to_string().contains("rs_test_1"));
}

#[test]
fn replay_is_not_sent_to_a_route_that_does_not_return_encrypted_reasoning() {
    let body = body_of(request(
        "gpt-4.1",
        vec![ChatMessage::text("user", "q"), signed("text", vec![], SIG)],
    ));
    assert!(!body.to_string().contains("rs_test_1"));
}
