use super::{DATA_SHARING_NOTE, LocalModel, ToolSupport, tool_note};

fn model(tools: ToolSupport) -> LocalModel {
    LocalModel {
        id: "m".into(),
        tools,
    }
}

#[test]
fn a_model_known_to_call_tools_gets_no_warning() {
    assert_eq!(tool_note(&model(ToolSupport::Yes)), None);
}

#[test]
fn a_model_that_cannot_call_tools_is_warned_about() {
    let note = tool_note(&model(ToolSupport::No)).expect("a warning");
    assert!(
        note.starts_with("warning:") && note.contains("cannot call tools"),
        "{note}"
    );
}

#[test]
fn an_unknown_capability_is_never_claimed_as_support() {
    let note = tool_note(&model(ToolSupport::Unknown)).expect("a note");
    assert!(note.contains("tool calls not confirmed"), "{note}");
    assert!(!note.contains("supports"), "{note}");
}

#[test]
fn the_data_sharing_note_names_the_setting_and_leaves_the_call_to_the_user() {
    assert!(DATA_SHARING_NOTE.contains("allow_data_sharing = true"));
    assert!(DATA_SHARING_NOTE.contains("your call"));
}
