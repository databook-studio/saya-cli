//! Images and prefix stability in the request body.

use super::*;

fn png() -> ImageBlock {
    ImageBlock {
        media_type: "image/png".into(),
        data_base64: "AQID".into(),
    }
}

#[test]
fn a_user_image_is_an_input_image_part_with_a_data_url() {
    let message = ChatMessage::text("user", "look").with_images(vec![png()]);
    let body = body_of(request("gpt-5", vec![message]));
    let parts = &body["input"][0]["content"];
    assert_eq!(parts[0], json!({"type": "input_text", "text": "look"}));
    assert_eq!(parts[1]["type"], "input_image");
    assert!(
        parts[1]["image_url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
}

#[test]
fn a_tool_result_image_rides_a_following_user_item() {
    let result = tool_result("call_1", "see image").with_images(vec![png()]);
    let body = body_of(request("gpt-5", vec![result]));
    let input = body["input"].as_array().unwrap();
    assert_eq!(input.len(), 2);
    assert_eq!(input[0]["type"], "function_call_output");
    assert_eq!(input[0]["output"], "see image");
    assert_eq!(input[1]["role"], "user");
    assert_eq!(input[1]["content"][1]["type"], "input_image");
}

#[test]
fn a_second_turn_shares_a_byte_identical_prefix_with_the_first() {
    let first = vec![
        ChatMessage::text("system", "SYS"),
        ChatMessage::text("user", "q1"),
        assistant_with_calls("a1", vec![call("c1")]),
        tool_result("c1", "R1"),
    ];
    let mut second = first.clone();
    second.push(ChatMessage::text("assistant", "answer"));
    second.push(ChatMessage::text("user", "q2"));
    let one = body_of(request("gpt-5", first));
    let two = body_of(request("gpt-5", second));
    assert_eq!(one["instructions"], two["instructions"]);
    assert_eq!(one["tools"], two["tools"]);
    assert_eq!(one["prompt_cache_key"], two["prompt_cache_key"]);
    assert_eq!(one["include"], two["include"]);
    let earlier = one["input"].as_array().unwrap();
    let later = two["input"].as_array().unwrap();
    assert_eq!(&later[..earlier.len()], &earlier[..]);
}

#[test]
fn the_cache_key_is_the_system_text_digest_the_chat_route_uses() {
    let body = ResponsesRequest::from_request(
        request("gpt-5", vec![ChatMessage::text("system", "SYS")]),
        0.1,
        None,
        &Quirks::resolve("openai_responses", None, "gpt-5"),
    );
    assert_eq!(
        body.prompt_cache_key(),
        Some(crate::providers::openai::fnv1a_hex("SYS").as_str())
    );
}
