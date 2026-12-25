//! The real binary on a machine without a usable git: none on `PATH`, or one
//! that fails to run. Both fronts must open and work, in a plain folder and in
//! one that happens to hold a `.git`. A helper that only reads runs too.
#![cfg(unix)]

#[path = "support/saya_command.rs"]
mod saya_command;

#[path = "no_git/editor.rs"]
mod editor;
#[path = "mvp/session_question_budget/harness.rs"]
#[allow(dead_code)] // shared harness: this row uses part of it
mod harness;

use editor::{Editor, Machine};
use harness::ScriptStep;
use serde_json::json;

fn call(name: &str, arguments: serde_json::Value) -> ScriptStep {
    ScriptStep::ToolCall {
        name: name.into(),
        arguments,
    }
}

/// Open, write, shell, a refused `.git` write, then rewind the files.
fn works_over_acp(label: &str, fake_git: bool, dot_git: bool) {
    let machine = Machine::new(
        label,
        fake_git,
        dot_git,
        vec![
            call(
                "write",
                json!({"path": "made.txt", "content": "by the model"}),
            ),
            ScriptStep::Natural,
            call("shell", json!({"command": "echo shell > shell.txt"})),
            ScriptStep::Natural,
            call("write", json!({"path": ".git/config", "content": "owned"})),
            ScriptStep::Natural,
            // A helper that only reads: its own call and report, then the root's.
            call(
                "helpers",
                json!({"description": "look", "prompt": "list it", "subagent_type": "explore"}),
            ),
            call("glob", json!({"pattern": "*"})),
            ScriptStep::Natural,
            ScriptStep::Natural,
        ],
    );
    let mut editor = Editor::start(&machine);
    editor.call("initialize", json!({"protocolVersion": 1}));
    let opened = editor.call(
        "session/new",
        json!({"cwd": machine.folder, "mcpServers": []}),
    );
    let session = opened["result"]["sessionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{opened}"))
        .to_owned();
    for text in ["write it", "run it", "write git's config", "ask a helper"] {
        let prompt = json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]});
        editor.seen.clear();
        let answer = editor.call("session/prompt", prompt);
        assert_eq!(
            answer["result"]["stopReason"], "end_turn",
            "{text}: {answer}"
        );
    }
    let read = |name: &str| std::fs::read_to_string(machine.folder.join(name)).ok();
    assert_eq!(read("made.txt").as_deref(), Some("by the model"));
    assert_eq!(read("shell.txt").as_deref(), Some("shell\n"));
    assert_eq!(read(".git/config").as_deref(), dot_git.then_some("kept"));
    let seen = &editor.seen;
    let ran = seen.contains(r#""status":"done""#);
    assert!(
        ran && !seen.contains(r#""status":"failed""#),
        "the helper: {seen}"
    );
    let rewound = editor.call(
        "_saya/rewind",
        json!({"sessionId": session, "messageId": "msg-0", "scope": "files", "dryRun": false}),
    );
    assert!(rewound.get("result").is_some(), "{rewound}");
    assert_eq!(
        read("made.txt"),
        None,
        "the rewind removes the file: {rewound}"
    );
    machine.assert_git_never_prompted();
}

#[test]
fn an_editor_works_without_git_in_a_plain_folder() {
    works_over_acp("plain", false, false);
}

#[test]
fn an_editor_works_without_git_in_a_folder_with_a_dot_git() {
    works_over_acp("dot-git", false, true);
}

#[test]
fn an_editor_works_with_a_git_that_fails_to_run() {
    works_over_acp("failing", true, true);
}

#[test]
fn a_headless_run_writes_without_git() {
    for (label, fake_git, dot_git) in [("h-plain", false, false), ("h-failing", true, true)] {
        let machine = Machine::new(
            label,
            fake_git,
            dot_git,
            vec![
                call("write", json!({"path": "made.txt", "content": "headless"})),
                ScriptStep::Natural,
            ],
        );
        let output = machine
            .command(&["--mode", "accept-edits", "-p", "write it"])
            .output()
            .expect("saya starts");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{label}: {stderr}");
        assert_eq!(
            std::fs::read_to_string(machine.folder.join("made.txt"))
                .ok()
                .as_deref(),
            Some("headless"),
            "{label}: {stderr}"
        );
    }
}

#[test]
fn a_command_that_needs_git_says_so_in_plain_words() {
    let machine = Machine::new("commands", false, true, Vec::new());
    let mut editor = Editor::start(&machine);
    editor.call("initialize", json!({"protocolVersion": 1}));
    let folder = json!({"cwd": machine.folder, "mcpServers": []});
    let session = editor.call("session/new", folder)["result"]["sessionId"].clone();
    for line in ["/commit", "/pr", "/review"] {
        let prompt = json!({"sessionId": session, "prompt": [{"type": "text", "text": line}]});
        let answer = editor.call("session/prompt", prompt);
        let said = format!("{answer}{}", editor.seen);
        assert!(said.contains("git is not installed"), "{line}: {said}");
        editor.seen.clear();
    }
}

/// What `session/new` answers when the machine, not the request, is at fault.
#[test]
fn an_environment_problem_has_its_own_sentence() {
    let broken: [(&str, &str, &str); 3] = [
        ("state", "SAYA_STATE_DB", "cannot write its data folder"),
        (
            "sessions",
            "SAYA_SESSION_DIR",
            "cannot write its data folder",
        ),
        ("home", "HOME", "cannot find your home folder"),
    ];
    for (label, variable, expected) in broken {
        let machine = Machine::new(label, false, false, Vec::new());
        // A file where a folder belongs: nothing can be made under it.
        let blocked = machine.folder.join("file");
        std::fs::write(&blocked, "x").unwrap();
        let mut command = machine.command(&["acp"]);
        match variable {
            "HOME" => command.env_remove("HOME").env_remove("SAYA_SESSION_DIR"),
            "SAYA_STATE_DB" => command.env(variable, blocked.join("s.sqlite3")),
            _ => command.env(variable, &blocked),
        };
        let mut editor = Editor::spawn(command);
        editor.call("initialize", json!({"protocolVersion": 1}));
        let params = json!({"cwd": machine.folder, "mcpServers": []});
        let answer = editor.call("session/new", params);
        let message = answer["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains(expected), "{label}: {answer}");
    }
}
