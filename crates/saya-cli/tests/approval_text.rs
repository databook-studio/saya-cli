//! An approval request draws what will run: no character in it can hide or
//! reorder the rest, and it says when the text had to be cleaned. The real
//! binary over ACP with a scripted provider.
#![cfg(unix)]

#[path = "mvp/session_question_budget/harness.rs"]
#[allow(dead_code)] // shared harness: this row uses part of it
mod harness;
#[path = "hostile_folder/machine.rs"]
#[allow(dead_code)] // shared with the hostile-folder rows
mod machine;

use harness::ScriptStep;
use machine::{Editor, Machine};
use serde_json::{Value, json};

/// Characters that paint as nothing, move the cursor or reorder a line.
const HIDDEN: [char; 7] = [
    '\u{1b}',
    '\r',
    '\u{202e}',
    '\u{2066}',
    '\u{061c}',
    '\u{2028}',
    '\u{e0041}',
];

fn strings(value: &Value, into: &mut String) {
    match value {
        Value::String(text) => into.push_str(text),
        Value::Array(items) => items.iter().for_each(|item| strings(item, into)),
        Value::Object(map) => map.iter().for_each(|(key, item)| {
            into.push_str(key);
            strings(item, into);
        }),
        _ => {}
    }
}

/// Everything the editor was sent for the one call asked about.
fn request_for(label: &str, name: &str, arguments: Value) -> String {
    let script = vec![
        ScriptStep::ToolCall {
            name: name.into(),
            arguments,
        },
        ScriptStep::Natural,
    ];
    let machine = Machine::new(label, script);
    let (mut editor, session) = Editor::open(&machine);
    editor.prompt(&session);
    assert_eq!(editor.asked.len(), 1, "{:?}", editor.asked);
    let mut all = String::new();
    strings(&editor.asked[0], &mut all);
    // The report sent before the request is drawn by clients too.
    for update in &editor.updates {
        let update = &update["params"]["update"];
        strings(&update["title"], &mut all);
        strings(&update["rawInput"], &mut all);
    }
    all
}

fn drawn_as_written(all: &str) {
    for hidden in HIDDEN {
        assert!(!all.contains(hidden), "{hidden:?} is in {all:?}");
    }
    assert!(all.contains("what runs is unchanged"), "{all:?}");
}

#[test]
fn a_command_cannot_hide_or_reorder_its_text() {
    let command: String = format!("echo safe {}", HIDDEN.iter().collect::<String>());
    drawn_as_written(&request_for(
        "text-shell",
        "shell",
        json!({"command": command}),
    ));
}

#[test]
fn a_file_change_cannot_either() {
    let content: String = HIDDEN.iter().collect();
    let arguments = json!({"path": "made.txt", "content": format!("a{content}b\n")});
    drawn_as_written(&request_for("text-write", "write", arguments));
}

#[test]
fn plain_text_is_stated_without_the_note() {
    let all = request_for("text-plain", "shell", json!({"command": "touch made\r\n"}));
    assert!(!all.contains("what runs is unchanged"), "{all:?}");
}
