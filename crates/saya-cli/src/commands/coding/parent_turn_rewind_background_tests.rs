//! `/undo` and `/rewind` stay allowed while a background helper runs: a helper
//! only reads, so the rewind is never refused for it. What it saw is not what
//! is on disk afterwards, so its result — and one already queued — says so.
#![cfg(unix)]

use super::super::super::background::view::HelperState;
use super::super::parent_turn_fixture::in_place_writing;
use super::super::parent_turn_provider::Scripted;
use super::records::{read, turn, two_writes};
use saya_types::AgentId;

#[tokio::test]
async fn a_rewind_with_a_helper_running_is_allowed_and_marks_its_result() {
    let provider = Scripted::start_with_script(two_writes());
    let fixture = in_place_writing("bg-rewind", &provider.endpoint).await;
    let folder = fixture.root.join("repo");
    turn(&fixture.job, None).await;
    turn(&fixture.job, Some("second message")).await;
    assert_eq!(read(&folder, "turn-two.txt").as_deref(), Some("two\n"));

    let background = &fixture.job.background;
    let running = AgentId::parse("helper-1").unwrap();
    let queued = AgentId::parse("helper-2").unwrap();
    background.push_for_test(running.clone(), "explore", "scan the tree");
    background.push_for_test(queued.clone(), "explore", "already done");
    let body = |agent: &str| format!(r#"{{"summary":"{agent} looked"}}"#);
    background.finish(&queued, true, body("helper-2"), None);

    let before_second = fixture.job.rewind_store().list().expect("the store lists")[0].turn;
    let report = fixture
        .job
        .model_rewind(Some(&before_second.to_string()), None)
        .await
        .expect("a rewind is not refused for a helper that only reads");
    assert_eq!(report["checkpoint"], serde_json::json!(before_second));
    assert_eq!(read(&folder, "turn-two.txt"), None, "the file is back");
    assert_eq!(
        background
            .rows()
            .iter()
            .filter(|row| row.state == HelperState::Running)
            .count(),
        1,
        "the helper still runs"
    );

    background.finish(&running, true, body("helper-1"), None);
    let mut messages = Vec::new();
    background.results().set_turn(3);
    background.results().deliver(&mut messages);
    let texts: Vec<&str> = messages.iter().map(|m| m.content.as_str()).collect();
    assert!(
        texts[0]
            .lines()
            .next()
            .unwrap()
            .ends_with("files were rewound since this ran]"),
        "queued before the rewind: {}",
        texts[0]
    );
    assert!(
        texts[1].contains("\"note\":\"files were rewound since this ran\""),
        "running through the rewind: {}",
        texts[1]
    );
}
