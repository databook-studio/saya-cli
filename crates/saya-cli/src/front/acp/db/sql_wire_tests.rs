//! How a SQL event is shaped for the host: column kinds, integers a
//! JavaScript host cannot hold, bounds, and what is redacted.

use saya_types::QueryResult;
use serde_json::{Value, json};

use super::sql_wire::{MAX_BYTES, event, max_rows};
use crate::agent::tools::{SqlEvent, SqlStatus};

fn ok(columns: &[&str], rows: Vec<Value>, truncated: bool) -> SqlEvent {
    SqlEvent {
        tool: "bounded_sql_query",
        connection: "c".into(),
        sql: "SELECT 1".into(),
        status: SqlStatus::Ok,
        result: Some(QueryResult {
            columns: columns.iter().map(|c| (*c).to_owned()).collect(),
            row_count: rows.len(),
            rows,
            truncated,
            executed_sql: String::new(),
        }),
        elapsed_ms: 3,
        error: None,
    }
}

#[test]
fn column_kinds_follow_the_values() {
    let rows = vec![
        json!([1, 1.5, "a", true, [1], null, 1, 1]),
        json!([2, 2, "b", false, {"k": 1}, null, "x", 2.5]),
    ];
    let wire = event(
        "q1",
        &ok(&["i", "n", "s", "b", "j", "z", "m", "f"], rows, false),
    );
    let kinds: Vec<&str> = wire["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "integer", "number", "string", "boolean", "json", "unknown", "mixed", "number"
        ]
    );
}

#[test]
fn integers_beyond_what_a_js_host_holds_go_as_text_for_the_whole_column() {
    let rows = vec![json!([9_007_199_254_740_993_i64, 1]), json!([7, 2])];
    let wire = event("q1", &ok(&["big", "small"], rows, false));
    assert_eq!(wire["columns"][0]["type"], "bigint");
    assert_eq!(wire["columns"][1]["type"], "integer");
    assert_eq!(wire["rows"], json!([["9007199254740993", 1], ["7", 2]]));
}

#[test]
fn rows_past_the_row_cap_are_cut_and_marked() {
    let rows: Vec<Value> = (0..max_rows() + 5).map(|n| json!([n])).collect();
    let wire = event("q1", &ok(&["n"], rows, false));
    assert_eq!(wire["rowCount"], max_rows());
    assert_eq!(wire["truncated"], true);
}

#[test]
fn rows_past_the_byte_bound_are_cut_and_marked() {
    let rows: Vec<Value> = (0..40)
        .map(|_| json!(["y".repeat(MAX_BYTES / 10)]))
        .collect();
    let wire = event("q1", &ok(&["t"], rows, false));
    assert!(wire["rowCount"].as_u64().unwrap() < 40);
    assert!(
        Value::Array(wire["rows"].as_array().unwrap().clone())
            .to_string()
            .len()
            <= MAX_BYTES
    );
    assert_eq!(wire["truncated"], true);
}

#[test]
fn a_result_the_connector_cut_stays_marked_cut() {
    let wire = event("q1", &ok(&["n"], vec![json!([1])], true));
    assert_eq!(wire["truncated"], true);
}

#[test]
fn sql_and_error_are_redacted_and_rows_are_not() {
    let mut e = ok(&["n"], vec![json!(["password=raw-value"])], false);
    e.sql = "SELECT 'password=hunter2' -- postgres://u:SENTINEL@h/d".into();
    e.error = Some("failed on postgres://u:SENTINEL@h/d\nsecond line".into());
    let wire = event("q1", &e);
    let text = format!("{}{}", wire["sql"], wire["error"]);
    assert!(
        !text.contains("SENTINEL") && !text.contains("hunter2"),
        "{text}"
    );
    assert!(!wire["error"].as_str().unwrap().contains('\n'));
    assert_eq!(wire["rows"], json!([["password=raw-value"]]));
}

#[test]
fn an_event_with_no_result_has_the_same_fields_empty() {
    let mut e = ok(&[], vec![], false);
    e.result = None;
    e.status = SqlStatus::Running;
    let wire = event("q9", &e);
    for key in [
        "queryId",
        "connection",
        "sql",
        "status",
        "columns",
        "rows",
        "rowCount",
        "truncated",
        "elapsedMs",
    ] {
        assert!(wire.get(key).is_some(), "{key}");
    }
    assert_eq!(wire["rowCount"], 0);
    assert!(wire.get("error").is_none());
}
