//! A `/review` turn that fails still gives the session its mode back: the guard
//! is released on the line's own path, not only in the guard's own tests.
#![cfg(all(test, unix))]

use std::fs;

use saya_agent::ApprovalPolicy;
use saya_store::RedactedSession;

use super::restate_tests::{case, session};
use super::{Begun, LineChat};

/// The endpoint the fixture states is unreachable, so the turn fails; the cell
/// the run's calls read holds what the session held before it.
#[test]
fn a_failed_review_turn_restores_the_session_mode() {
    let base = case("review-failed");
    let chat = match LineChat::begin(session(&base), RedactedSession::default()) {
        Ok(Begun::Open { chat, .. }) => chat,
        Ok(Begun::Refused { sentence }) => panic!("refused: {sentence}"),
        Err(error) => panic!("not composed: {error}"),
    };
    let cell = chat.lock().mode_cell().expect("the opened run has a cell");
    assert_eq!(cell.get(), ApprovalPolicy::Bypass, "the fixture's mode");
    let _ = chat.send_review("review the changes".to_owned());
    assert_eq!(
        cell.get(),
        ApprovalPolicy::Bypass,
        "the mode is back after a turn that did not succeed"
    );
    chat.end_prepared_run();
    drop(chat);
    let _ = fs::remove_dir_all(&base);
}
