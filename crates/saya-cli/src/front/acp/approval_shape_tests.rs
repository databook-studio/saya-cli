//! The shapes no scripted turn here reaches: MCP tools, plans, statements,
//! a change too large for a diff.

use serde_json::{Value, json};

use super::shown;
use crate::chat::Question;

fn question(facts: &str, call: Value) -> Question {
    Question {
        facts: facts.to_owned(),
        change: crate::change_diff::rows_of(&call),
        call: Some(Box::new(call)),
        ..Question::default()
    }
}

#[test]
fn an_mcp_call_states_its_arguments_and_redacts_them() {
    let arguments = json!({"env": "API_KEY=sk-live-0123456789abcdef", "note": "hi"});
    let call = json!({"mcp_call": {"tool": "mcp__a__send", "arguments": arguments}});
    let facts = format!("mcp__a__send with {arguments}");
    let out = shown("mcp__a__send", &question(&facts, call));
    let all = format!("{} {} {:?}", out.title, out.content, out.raw_input);
    assert!(!all.contains("0123456789abcdef"), "{all}");
    assert!(out.title.starts_with("mcp__a__send with "), "{}", out.title);
    assert_eq!(out.kind, "other");
    assert_eq!(out.raw_input.unwrap()["note"], "hi");
}

/// The question is the whole of what is asked, wherever an address and an `@`
/// stand in it.
#[test]
fn a_question_with_an_address_keeps_its_beginning() {
    let command = "make clean && curl https://a.example/x -d me@b.example";
    let out = shown(
        "shell",
        &question(&format!("in: .\n$ {command}"), json!({"command": command})),
    );
    assert_eq!(out.title, command);
    assert_eq!(
        out.content["content"]["text"],
        format!("in: .\n$ {command}")
    );
    assert_eq!(out.raw_input.unwrap()["command"], command);

    let arguments = json!({"a": "first", "b": "https://a.example/ me@b.example"});
    let call = json!({"mcp_call": {"tool": "mcp__a__send", "arguments": arguments}});
    let facts = format!("mcp__a__send with {arguments}");
    let out = shown("mcp__a__send", &question(&facts, call));
    assert!(out.title.starts_with("mcp__a__send with "), "{}", out.title);
    assert_eq!(out.raw_input.unwrap(), arguments);
}

#[test]
fn a_plan_of_many_lines_says_its_title_is_one_of_them() {
    let plan = "1. add the table\n2. migrate\n3. verify";
    let out = shown("", &question(plan, json!({"plan": plan})));
    assert_eq!(out.title, "1. add the table … (+2 more lines)");
    assert_eq!(out.content["content"]["text"], plan);
}

#[test]
fn a_statement_is_the_title_and_its_connection_is_in_the_content() {
    let call = json!({"sql": "SELECT 1\nFROM t", "connection": "studio"});
    let out = shown(
        "bounded_sql_query",
        &question("on: studio\nSELECT 1\nFROM t", call),
    );
    assert_eq!(out.title, "SELECT 1 … (+1 more line)");
    assert_eq!(
        out.content["content"]["text"],
        "on: studio\nSELECT 1\nFROM t"
    );
}

#[test]
fn a_change_too_large_for_a_diff_shows_its_rows_and_says_so() {
    let call = json!({"path": "big.txt", "content": "line\n".repeat(4000)});
    let out = shown("write", &question("path: big.txt", call));
    let text = out.content["content"]["text"].as_str().unwrap();
    assert!(text.starts_with("path: big.txt\n"), "{text}");
    assert!(
        text.contains("diff omitted: big.txt changes 20000 bytes"),
        "{text}"
    );
    assert_eq!(out.raw_input, Some(json!({"path": "big.txt"})));
}

#[test]
fn a_command_over_the_raw_input_bound_is_cut_and_says_so() {
    let command = format!("echo {}", "é".repeat(2000));
    let facts = format!("in: .\n$ {command}");
    let out = shown("shell", &question(&facts, json!({"command": command})));
    let raw = out.raw_input.unwrap();
    assert_eq!(raw["truncated"], true);
    assert!(raw["command"].as_str().unwrap().ends_with("… [cut]"));
    assert!(
        out.content["content"]["text"]
            .as_str()
            .unwrap()
            .ends_with(&command)
    );
}

#[test]
fn a_workers_bare_path_is_a_delete_when_the_write_family_asks() {
    let mut asked = question("path: old.txt", json!({"path": "old.txt"}));
    asked.caller = "Helper helper-1 wants to change a workspace file for job j".into();
    let out = shown("", &asked);
    assert_eq!((out.kind, out.title.as_str()), ("delete", "Delete old.txt"));
}

#[test]
fn a_reason_is_the_first_thing_an_editor_is_shown_and_its_absence_changes_nothing() {
    let call = json!({"command": "git status"});
    let mut asked = question("git status", call);
    let plain = super::super::permission::request("s", "c", "shell", &asked);
    asked.why = Some("this folder's Git settings can run programs");
    let told = super::super::permission::request("s", "c", "shell", &asked);
    let content = told["toolCall"]["content"].as_array().unwrap();
    assert_eq!(
        content[0]["content"]["text"],
        "Asking because this folder's Git settings can run programs."
    );
    assert_eq!(
        content[1..],
        plain["toolCall"]["content"].as_array().unwrap()[..]
    );
    assert_eq!(told["options"], plain["options"]);
}
