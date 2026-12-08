//! What a resume says about the record it opened.

use super::resumed_notice;
use saya_store::{RedactedSession, RedactedTurn};

fn turn(user: &str) -> RedactedTurn {
    RedactedTurn {
        user: user.to_owned(),
        assistant: String::from("an answer"),
        database_derived: false,
        tools: Vec::new(),
        ..Default::default()
    }
}

#[test]
fn a_notice_counts_turns_and_names_the_direct_commands_it_cannot_replay() {
    let record = RedactedSession {
        id: String::from("s-1"),
        turns: vec![turn("how many orders")],
        direct_commands: 3,
        ..Default::default()
    };
    let notice = resumed_notice(&record);
    assert!(
        notice.ends_with("1 turn, 3 direct commands (their results are not kept)"),
        "{notice}"
    );
}

#[test]
fn a_notice_of_only_direct_work_does_not_say_the_session_was_empty() {
    let record = RedactedSession {
        id: String::from("s-2"),
        direct_commands: 1,
        ..Default::default()
    };
    let notice = resumed_notice(&record);
    assert!(
        notice.contains("1 direct command (its result is not kept)"),
        "{notice}"
    );
}

#[test]
fn a_notice_with_no_direct_commands_is_unchanged() {
    let record = RedactedSession {
        id: String::from("s-3"),
        turns: vec![turn("a"), turn("b")],
        ..Default::default()
    };
    assert_eq!(resumed_notice(&record), "resumed a — 2 turns");
}
