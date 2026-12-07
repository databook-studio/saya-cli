//! A steered turn in the export: both answers, the steer between them, and the
//! provider line naming the preset in force.

use super::markdown::render_markdown;
use super::tests_render::{context, fixture, turn};
use saya_store::RedactedSteer;

const FIRST: &str = "The test passes after the fix.";
const SECOND: &str = "Le test passe apres la correction.";
const STEER: &str = "Also answer in French.";

fn steered() -> saya_store::RedactedSession {
    let mut record = fixture();
    let mut one = turn(
        "Does the test pass?",
        &format!("{FIRST}\n\n{SECOND}"),
        Vec::new(),
    );
    one.steers = vec![RedactedSteer {
        text: STEER.into(),
        after: FIRST.len(),
    }];
    record.turns = vec![one];
    record
}

#[test]
fn the_steer_sits_between_the_two_answers() {
    let text = render_markdown(&steered(), &context()).text;
    let marker = format!("> ↳ steered: {STEER}");
    let (first, steer, second) = (text.find(FIRST), text.find(&marker), text.find(SECOND));
    assert!(
        matches!((first, steer, second), (Some(a), Some(b), Some(c)) if a < b && b < c),
        "answer, steer, answer in that order:\n{text}"
    );
    assert!(
        text.contains(&format!("{FIRST}\n\n{marker}\n\n{SECOND}")),
        "each is its own paragraph:\n{text}"
    );
}

#[test]
fn a_steer_offset_outside_the_answer_is_read_clamped() {
    let mut record = steered();
    record.turns[0].steers[0].after = 10_000;
    let text = render_markdown(&record, &context()).text;
    assert!(text.contains(&format!("> ↳ steered: {STEER}")), "{text}");
    record.turns[0].assistant = "é".repeat(4);
    record.turns[0].steers[0].after = 3;
    let text = render_markdown(&record, &context()).text;
    assert!(text.contains("steered"), "{text}");
}

#[test]
fn a_multi_line_steer_stays_quoted() {
    let mut record = steered();
    record.turns[0].steers[0].text = "one\ntwo".into();
    let text = render_markdown(&record, &context()).text;
    assert!(text.contains("> ↳ steered: one\n> two\n"), "{text}");
}

#[test]
fn the_header_names_the_preset_and_the_protocol_otherwise() {
    let mut record = fixture();
    record.provider = "openai_compatible".into();
    record.provider_preset = Some("openrouter".into());
    let text = render_markdown(&record, &context()).text;
    assert!(text.contains("- Provider: openrouter\n"), "{text}");
    assert!(!text.contains("openai_compatible"), "{text}");
    record.provider_preset = None;
    let text = render_markdown(&record, &context()).text;
    assert!(text.contains("- Provider: openai_compatible\n"), "{text}");
}
