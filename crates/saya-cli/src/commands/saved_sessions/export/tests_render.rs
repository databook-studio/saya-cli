//! Renderer tests: the header, each settled turn with its steps, the direct
//! command count line, and the two bounds with their footers.

use super::markdown::{Cut, render_markdown};
use super::{Bounds, ExportContext};
use saya_store::{RedactedSession, RedactedToolMetadata, RedactedTurn};

pub(super) const HOME: &str = "/home/ana";

pub(super) fn tool(name: &str, status: &str) -> RedactedToolMetadata {
    RedactedToolMetadata {
        name: name.into(),
        status: status.into(),
        ..Default::default()
    }
}

pub(super) fn turn(user: &str, assistant: &str, tools: Vec<RedactedToolMetadata>) -> RedactedTurn {
    RedactedTurn {
        user: user.into(),
        assistant: assistant.into(),
        database_derived: false,
        tools,
        ..Default::default()
    }
}

pub(super) fn fixture() -> RedactedSession {
    RedactedSession {
        id: "20260826-143210-9f3a".into(),
        profile: Some("warehouse".into()),
        included_profiles: vec!["crm".into()],
        provider: "anthropic".into(),
        model: "model-one".into(),
        provider_endpoint: Some("https://user:hunter2@llm.internal.example/v1".into()),
        workspace_root: Some(format!("{HOME}/projects/pricing")),
        turns: vec![
            turn(
                "How many orders shipped last week?",
                "There were 42 shipped orders.",
                vec![
                    tool("bounded_sql_query", "ok"),
                    tool("schema_discovery", "ok"),
                ],
            ),
            turn("And the week before?", "There were 37.", Vec::new()),
        ],
        direct_commands: 3,
        ..Default::default()
    }
}

pub(super) fn context() -> ExportContext {
    ExportContext {
        home: Some(HOME.into()),
        updated_unix_ms: Some(1_788_000_000_000),
        bounds: Bounds::default(),
    }
}

#[test]
fn header_names_the_session_without_endpoints_or_users() {
    let text = render_markdown(&fixture(), &context()).text;
    assert!(
        text.starts_with("# Saya session 20260826-143210-9f3a\n"),
        "{text}"
    );
    for expected in [
        "- Folder: ~/projects/pricing",
        "- Started: 2026-08-26 14:32:10 UTC",
        "- Updated: 2026-08-29 10:40:00 UTC",
        "- Provider: anthropic",
        "- Model: model-one",
        "- Connections: warehouse, crm",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in\n{text}");
    }
    for leaked in ["hunter2", "llm.internal", "/home/ana"] {
        assert!(!text.contains(leaked), "{leaked} leaked:\n{text}");
    }
}

#[test]
fn turns_carry_message_answer_and_one_line_steps() {
    let text = render_markdown(&fixture(), &context()).text;
    assert!(text.contains("## Turn 1"), "{text}");
    assert!(
        text.contains("> How many orders shipped last week?"),
        "{text}"
    );
    assert!(text.contains("There were 42 shipped orders."), "{text}");
    assert!(
        text.contains("- Query database (`bounded_sql_query`): ok"),
        "{text}"
    );
    assert!(
        text.contains("- Read schema (`schema_discovery`): ok"),
        "{text}"
    );
    assert!(text.contains("## Turn 2"), "{text}");
}

#[test]
fn direct_commands_are_counted_not_replayed() {
    let text = render_markdown(&fixture(), &context()).text;
    assert!(text.contains("3 direct commands not replayed."), "{text}");
    let mut one = fixture();
    one.direct_commands = 1;
    assert!(
        render_markdown(&one, &context())
            .text
            .contains("1 direct command not replayed.")
    );
    one.direct_commands = 0;
    assert!(
        !render_markdown(&one, &context())
            .text
            .contains("not replayed")
    );
}

#[test]
fn a_multiline_step_status_stays_on_one_line() {
    let mut record = fixture();
    record.turns[0].tools = vec![tool("shell", "failed\n## Injected heading")];
    let text = render_markdown(&record, &context()).text;
    assert!(
        text.contains("(`shell`): failed ## Injected heading"),
        "{text}"
    );
    assert!(!text.contains("\n## Injected"), "{text}");
}

#[test]
fn the_turn_cap_cuts_with_a_footer() {
    let mut record = fixture();
    record.turns = (0..5)
        .map(|n| turn(&format!("q{n}"), "a", Vec::new()))
        .collect();
    let mut ctx = context();
    ctx.bounds.turns = 3;
    let rendered = render_markdown(&record, &ctx);
    assert_eq!(rendered.turns_written, 3);
    assert_eq!(rendered.cut, Some(Cut::Turns));
    assert!(rendered.text.contains("## Turn 3"), "{}", rendered.text);
    assert!(!rendered.text.contains("## Turn 4"), "{}", rendered.text);
    assert!(
        rendered
            .text
            .contains("Transcript cut at turn 3 of 5 (turn limit 3)."),
        "{}",
        rendered.text
    );
}

#[test]
fn the_byte_cap_cuts_with_a_footer_and_is_never_exceeded() {
    let mut record = fixture();
    record.turns = (0..50)
        .map(|n| turn(&format!("question {n}"), &"x".repeat(200), Vec::new()))
        .collect();
    let mut ctx = context();
    ctx.bounds.bytes = 4096;
    let rendered = render_markdown(&record, &ctx);
    assert_eq!(rendered.cut, Some(Cut::Bytes));
    assert!(rendered.text.len() <= 4096, "{}", rendered.text.len());
    assert!(rendered.turns_written < 50);
    assert!(
        rendered.text.contains("Transcript cut at turn"),
        "{}",
        rendered.text
    );
    assert!(
        rendered.text.contains("byte limit 4096"),
        "{}",
        rendered.text
    );
}

#[test]
fn an_uncut_transcript_has_no_footer() {
    let rendered = render_markdown(&fixture(), &context());
    assert_eq!(rendered.cut, None);
    assert_eq!(rendered.turns_written, 2);
    assert!(!rendered.text.contains("Transcript cut"));
}
