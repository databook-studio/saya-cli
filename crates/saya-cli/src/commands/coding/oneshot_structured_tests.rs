//! Loading, extraction and settlement of a structured answer, without a run.

use super::*;

fn schema() -> StructuredSchema {
    StructuredSchema::load(r#"{"type":"object","required":["n"]}"#).unwrap()
}

#[test]
fn extraction_takes_the_whole_answer_or_one_fenced_block() {
    assert!(schema().check(r#" {"n":1} "#).is_ok());
    assert!(schema().check("note\n```json\n{\"n\":1}\n```\nbye").is_ok());
    assert!(schema().check("```\n{\"n\":1}\n```").is_ok());
    assert!(schema().check("just prose").is_err());
    let two = "```json\n{\"n\":1}\n```\n```json\n{\"n\":2}\n```";
    assert!(schema().check(two).unwrap_err()[0].contains("more than one"));
}

#[test]
fn load_refuses_oversize_and_non_object_schemas() {
    assert!(StructuredSchema::load("[1]").is_err());
    let big = format!(r#"{{"description":"{}"}}"#, "x".repeat(MAX_SCHEMA_BYTES));
    assert!(StructuredSchema::load(&big).unwrap_err().contains("larger"));
    assert!(StructuredSchema::load("/no/such/file.json").is_err());
}

#[test]
fn the_instruction_and_repair_message_are_bounded_and_quote_errors() {
    let task = schema().task_with_instruction("count");
    assert!(task.starts_with("count\n\n") && task.contains("JSON Schema"));
    let long = vec!["e".repeat(400); 20];
    let message = schema().repair_message(&long);
    assert!(message.chars().count() < MAX_REPAIR_ERROR_CHARS + 300);
}

#[test]
fn settle_states_structured_or_the_distinct_failure() {
    let mut ok = json!({"result": "x", "exit_code": 0});
    assert_eq!(settle(&mut ok, &Ok(json!({"n": 1})), true), 0);
    assert_eq!(ok["structured"], json!({"n": 1}));
    assert_eq!(ok["result"], "{\"n\":1}");
    let mut bad = json!({"result": "x", "exit_code": 0});
    assert_eq!(settle(&mut bad, &Err(vec!["$: nope".into()]), false), 7);
    assert_eq!(bad["subtype"], SCHEMA_SUBTYPE);
    assert_eq!(bad["structured_errors"], json!(["$: nope"]));
}
