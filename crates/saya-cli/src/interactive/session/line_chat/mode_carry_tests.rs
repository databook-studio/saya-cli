//! The mode the user stated holds across a replaced run: a session launched in
//! plan opens read-only, and `/clear` or a model change does not put the next
//! run back on the launch's mode.
#![cfg(all(test, unix))]

use std::fs;

use saya_agent::ApprovalPolicy;
use saya_store::RedactedSession;

use super::restate_tests::{case, session};
use super::{Begun, LineChat, Said};
use crate::agent::turn_config::PromptOverrides;

fn open(parts: super::open::LineSession) -> Box<LineChat> {
    match LineChat::begin(parts, RedactedSession::default()) {
        Ok(Begun::Open { chat, .. }) => chat,
        Ok(Begun::Refused { sentence }) => panic!("refused: {sentence}"),
        Err(error) => panic!("not composed: {error}"),
    }
}

fn mode(chat: &LineChat) -> ApprovalPolicy {
    chat.mode_cell().expect("a run is open").get()
}

fn another_model() -> PromptOverrides {
    PromptOverrides {
        model: Some("another-model".into()),
        ..PromptOverrides::default()
    }
}

#[test]
fn a_session_in_plan_opens_read_only() {
    let base = case("plan-launch");
    let mut parts = session(&base);
    parts.mode = ApprovalPolicy::Ask;
    parts.plan = true;
    let chat = open(parts);
    assert_eq!(mode(&chat), ApprovalPolicy::ReadOnly);
    chat.end_prepared_run();
    drop(chat);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn a_replaced_run_keeps_the_stated_mode() {
    let base = case("mode-carry");
    let mut parts = session(&base);
    parts.mode = ApprovalPolicy::Ask;
    let chat = open(parts);
    chat.mode_cell()
        .unwrap()
        .set(ApprovalPolicy::ReadOnly)
        .unwrap();

    assert_eq!(chat.clear(), Said::Nothing);
    assert_eq!(mode(&chat), ApprovalPolicy::ReadOnly, "after /clear");
    assert_eq!(chat.restate(another_model()), Said::Nothing);
    assert_eq!(mode(&chat), ApprovalPolicy::ReadOnly, "after /model");

    // Leaving it is carried the same way.
    chat.mode_cell().unwrap().set(ApprovalPolicy::Ask).unwrap();
    assert_eq!(chat.clear(), Said::Nothing);
    assert_eq!(mode(&chat), ApprovalPolicy::Ask);
    chat.end_prepared_run();
    drop(chat);
    let _ = fs::remove_dir_all(&base);
}
