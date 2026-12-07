//! An image on a USER message, per adapter: the recorded wire shape each
//! provider documents for a user turn that carries one, and the proof that a
//! user message without an image is exactly the request it always was.
//!
//! Shapes: Anthropic Messages `image` content blocks with a base64 `source`
//! (platform.claude.com/docs/en/build-with-claude/vision); OpenAI chat
//! `image_url` parts holding a data URL (platform.openai.com/docs/guides/images-vision);
//! Gemini `inline_data` parts with `mime_type` and `data`
//! (ai.google.dev/gemini-api/docs/image-understanding); Ollama's `images` array
//! of base64 strings on a message (docs.ollama.com/api/chat).

use super::anthropic_request::{EffortSource, build_body as anthropic_body};
use super::gemini_request::build_body as gemini_body;
use super::quirks::Quirks;
use super::wire::{ReplayShape, messages as wire_messages};
use crate::{ChatMessage, ChatRequest, ImageBlock};
use serde_json::json;

fn png() -> ImageBlock {
    ImageBlock {
        media_type: "image/png".into(),
        data_base64: "AAAA".into(),
    }
}

fn jpeg() -> ImageBlock {
    ImageBlock {
        media_type: "image/jpeg".into(),
        data_base64: "BBBB".into(),
    }
}

fn user(images: Vec<ImageBlock>) -> ChatMessage {
    ChatMessage::text("user", "what is in this?").with_images(images)
}

fn request(message: ChatMessage) -> ChatRequest {
    ChatRequest {
        model: "m".into(),
        messages: vec![message],
        ..Default::default()
    }
}

fn anthropic(message: ChatMessage) -> serde_json::Value {
    anthropic_body(
        request(message),
        1024,
        None,
        EffortSource::Stated,
        &Quirks::anthropic_native(),
    )
}

#[test]
fn anthropic_user_images_ride_image_blocks_before_the_text() {
    let body = anthropic(user(vec![png(), jpeg()]));
    assert_eq!(
        body["messages"][0],
        json!({"role": "user", "content": [
            {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AAAA"}},
            {"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": "BBBB"}},
            {"type": "text", "text": "what is in this?"}
        ]})
    );
}

#[test]
fn openai_user_images_ride_image_url_parts_of_the_same_message() {
    let wire = wire_messages(vec![user(vec![png()])], ReplayShape::None);
    let value = serde_json::to_value(&wire).expect("serializes");
    assert_eq!(
        value.as_array().map(Vec::len),
        Some(1),
        "no follow-up message: {value}"
    );
    assert_eq!(
        value[0],
        json!({"role": "user", "content": [
            {"type": "text", "text": "what is in this?"},
            {"type": "image_url", "image_url": {"url": "data:image/png;base64,AAAA"}}
        ]})
    );
}

#[test]
fn gemini_user_images_ride_inline_data_parts() {
    let body = gemini_body(request(user(vec![png()])), None, None);
    assert_eq!(
        body["contents"][0],
        json!({"role": "user", "parts": [
            {"text": "what is in this?"},
            {"inline_data": {"mime_type": "image/png", "data": "AAAA"}}
        ]})
    );
}

#[test]
fn ollama_user_images_ride_the_images_field() {
    let body = serde_json::to_value(super::ollama_wire::request(request(user(vec![
        png(),
        jpeg(),
    ]))))
    .expect("serializes");
    assert_eq!(
        body["messages"][0],
        json!({"role": "user", "content": "what is in this?", "images": ["AAAA", "BBBB"]})
    );
}

/// A user message with no image is the request it always was, on every
/// adapter: no `images` key, no parts array, no extra message.
#[test]
fn a_user_message_without_an_image_is_byte_identical_to_before() {
    let plain = || ChatMessage::text("user", "hello");
    assert_eq!(
        anthropic(plain())["messages"][0],
        json!({"role": "user", "content": "hello"})
    );
    assert_eq!(
        serde_json::to_value(wire_messages(vec![plain()], ReplayShape::None)).expect("ok"),
        json!([{"role": "user", "content": "hello"}])
    );
    assert_eq!(
        gemini_body(request(plain()), None, None)["contents"][0],
        json!({"role": "user", "parts": [{"text": "hello"}]})
    );
    assert_eq!(
        serde_json::to_value(super::ollama_wire::request(request(plain()))).expect("ok")["messages"]
            [0],
        json!({"role": "user", "content": "hello"})
    );
}
