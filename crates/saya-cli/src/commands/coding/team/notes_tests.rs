use std::sync::Arc;

use serde_json::json;

use super::notes::{is_test_command, note_call, open_issues, step_of};
use super::{TeamHub, TeamLink};
use crate::commands::coding::HelperFacts;

#[test]
fn a_step_names_the_tool_and_what_it_is_about() {
    assert_eq!(
        step_of("read", &json!({"path": "src/lib.rs"})),
        "read src/lib.rs"
    );
    assert_eq!(
        step_of("grep", &json!({"pattern": "fn main"})),
        "grep fn main"
    );
    assert_eq!(
        step_of("shell", &json!({"command": "cargo build --workspace"})),
        "shell cargo build --workspace"
    );
    assert_eq!(step_of("checklist", &json!({})), "checklist");
    assert_eq!(
        step_of("team_send", &json!({"to": "lead", "text": "secret"})),
        "team_send lead"
    );
}

#[test]
fn test_commands_are_told_from_other_commands() {
    for yes in [
        "cargo test -p saya-cli",
        "cargo nextest run --workspace",
        "pytest -q tests/",
        "npm test",
        "go test ./...",
        "cd app && pnpm test --watch=false",
    ] {
        assert!(is_test_command(yes), "{yes}");
    }
    for no in ["cargo build", "ls tests/", "echo cargo", "grep -r test src"] {
        assert!(!is_test_command(no), "{no}");
    }
}

#[test]
fn open_issues_are_read_from_the_end_of_a_report() {
    assert_eq!(
        open_issues("did it\nOpen issues: none"),
        Vec::<String>::new()
    );
    assert_eq!(
        open_issues("did it\nOpen issues: flaky test; docs not updated"),
        ["flaky test", "docs not updated"]
    );
    assert_eq!(
        open_issues("did it\nopen issues:\n- one\n* two\n\nfooter"),
        ["one", "two"]
    );
    assert!(open_issues("no such line").is_empty());
    let many = format!(
        "x\nOpen issues: {}",
        (0..9)
            .map(|n| format!("i{n}"))
            .collect::<Vec<_>>()
            .join("; ")
    );
    assert_eq!(open_issues(&many).len(), 5);
}

#[test]
fn a_call_is_noted_as_a_step_a_file_or_a_test() {
    let hub = Arc::new(TeamHub::default());
    hub.register(
        "helper-1",
        "w",
        &HelperFacts::default(),
        Arc::new(saya_agent::agent_mailbox().0),
    );
    let link = TeamLink {
        hub: Arc::clone(&hub),
        me: "helper-1".into(),
    };
    note_call(&link, "write", &json!({"path": "src/a.rs", "content": "x"}));
    note_call(&link, "edit", &json!({"path": "src/b.rs"}));
    note_call(&link, "shell", &json!({"command": "cargo test"}));
    note_call(&link, "read", &json!({"path": "src/c.rs"}));
    let worker = hub.worker("helper-1").unwrap();
    assert_eq!(
        worker.files,
        ["src/a.rs", "src/b.rs"],
        "reads are not changes"
    );
    assert_eq!(worker.step.as_deref(), Some("read src/c.rs"));
    assert_eq!(hub.tail_of("helper-1").tests, ["cargo test"]);
}
