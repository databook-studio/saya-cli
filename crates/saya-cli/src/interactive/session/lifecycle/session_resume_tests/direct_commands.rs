/// The count of direct commands is the one thing the record keeps of them: it
/// rides the state both ways, and a session with none writes no key.
#[test]
fn the_direct_command_count_survives_the_state_round_trip() {
    let mut state = SessionState::new("direct", None, "model");
    state.direct_commands = 3;
    let record = state.redacted();
    assert_eq!(record.direct_commands, 3, "the save carries the count");
    let back = super::state_from_redacted(record, &resume_defaults());
    assert_eq!(back.direct_commands, 3, "the resume restores the count");
}

#[test]
fn a_session_without_direct_commands_writes_no_count_key() {
    let state = SessionState::new("plain-direct", None, "model");
    let rewritten = serde_json::to_value(state.redacted()).unwrap();
    assert!(rewritten.get("direct_commands").is_none(), "{rewritten}");
}
