//! What the surface keeps of a session for the next launch: the model's settled
//! turns ride the session's state, so the exit save writes them and the picker
//! and a resume have a conversation to count and show.

#![cfg(unix)]

use std::time::{Duration, Instant};

use super::run_cmd::CmdPort;
use super::surface_fixture::{Fixture, surface};

/// Waits until the line's thread has finished what it was handed.
async fn idle(fixture: &Fixture) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while fixture.line.busy() || fixture.line.queued() {
        assert!(Instant::now() < deadline, "the line never went idle");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn a_settled_model_turn_is_in_the_sessions_state() {
    let fixture = surface("saved-turn").await;
    fixture.port.send("first message".to_owned());
    fixture.settle(1).await;
    idle(&fixture).await;

    let state = fixture.state();
    assert_eq!(state.turns.len(), 1, "one settled turn is kept");
    assert_eq!(state.turns[0].user, "first message");
    assert!(!state.turns[0].assistant.is_empty(), "the answer is kept");
}

#[tokio::test]
async fn a_clear_leaves_no_turns_in_the_state() {
    let fixture = surface("saved-clear").await;
    fixture.port.send("first message".to_owned());
    fixture.settle(1).await;
    idle(&fixture).await;
    assert_eq!(fixture.state().turns.len(), 1);

    fixture.op("/clear").await;
    idle(&fixture).await;
    assert!(
        fixture.state().turns.is_empty(),
        "a cleared conversation is not kept"
    );
}

#[tokio::test]
async fn an_issued_direct_command_is_counted_in_the_sessions_state() {
    use super::direct::Direct;
    let fixture = surface("saved-direct").await;
    assert_eq!(fixture.state().direct_commands, 0);
    fixture.port.direct(Direct::Sql {
        profile: None,
        sql: String::from("select 1"),
    });
    fixture.port.direct(Direct::Sql {
        profile: None,
        sql: String::from("select 2"),
    });
    assert_eq!(
        fixture.state().direct_commands,
        2,
        "each command is counted once"
    );
}

#[tokio::test]
async fn the_picker_row_of_a_saved_session_carries_its_command_count() {
    use saya_store::SessionStore as _;
    let fixture = surface("saved-picker").await;
    let mut state = crate::interactive::SessionState::new("s-direct", None, "m");
    state.workspace_root = Some(fixture.folder().to_string_lossy().into_owned());
    state.direct_commands = 2;
    fixture
        .deps()
        .store
        .save(state.redacted())
        .await
        .expect("the record saves");

    let rows = fixture.picker().await;
    let row = rows
        .iter()
        .find(|row| row.id == "s-direct")
        .expect("listed");
    assert_eq!((row.turns, row.commands), (0, 2), "{rows:#?}");
}

#[tokio::test]
async fn diff_with_recovery_off_hands_the_decision_to_the_surface_with_exact_words() {
    let fixture = surface("diff-off").await;
    fixture.op("/diff").await;
    let deadline = Instant::now() + Duration::from_secs(20);
    let said = loop {
        let said = fixture.words.lock().unwrap().clone();
        if !said.is_empty() || Instant::now() > deadline {
            break said;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let words = said
        .iter()
        .find_map(|line| line.strip_prefix("no recorded edits: "))
        .unwrap_or_else(|| panic!("the surface was handed the words: {said:?}"));
    assert!(
        words.contains("/diff session"),
        "names the form that needs recovery: {words}"
    );
    assert!(
        words.contains("/recovery on"),
        "and how to enable it: {words}"
    );
    assert!(
        words.contains("Ctrl+D"),
        "and the form that needs none: {words}"
    );
}
