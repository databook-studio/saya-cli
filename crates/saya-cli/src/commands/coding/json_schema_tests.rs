//! The supported schema subset, stated by example.

use super::*;
use serde_json::json;

fn errors(schema: &Value, value: Value) -> Vec<String> {
    check_schema(schema).expect("the schema is in the subset");
    validate(schema, &value)
}

#[test]
fn type_properties_and_required() {
    let schema = json!({"type":"object","properties":{"n":{"type":"integer"}},"required":["n"]});
    assert!(errors(&schema, json!({"n": 1})).is_empty());
    assert_eq!(errors(&schema, json!({"n": 1.5})).len(), 1);
    assert!(errors(&schema, json!({}))[0].contains("missing required property `n`"));
    assert!(errors(&schema, json!([]))[0].contains("expected object, found array"));
}

#[test]
fn items_enum_and_additional_properties() {
    let schema = json!({"type":"array","items":{"enum":["a","b"]}});
    assert!(errors(&schema, json!(["a", "b"])).is_empty());
    assert!(errors(&schema, json!(["a", "c"]))[0].starts_with("$[1]:"));
    let closed = json!({"type":"object","additionalProperties":false,"properties":{"a":{}}});
    assert!(errors(&closed, json!({"a": 1})).is_empty());
    assert!(errors(&closed, json!({"b": 1}))[0].contains("$.b"));
}

#[test]
fn numeric_and_length_bounds() {
    assert!(errors(&json!({"minimum":1,"maximum":3}), json!(2)).is_empty());
    assert_eq!(errors(&json!({"minimum":1}), json!(0)).len(), 1);
    assert_eq!(errors(&json!({"maximum":1}), json!(2)).len(), 1);
    assert_eq!(errors(&json!({"minLength":2}), json!("a")).len(), 1);
    assert_eq!(errors(&json!({"maxLength":1}), json!("héé")).len(), 1);
    assert!(errors(&json!({"maxLength":3}), json!("héé")).is_empty());
}

#[test]
fn type_unions_and_errors_are_bounded() {
    assert!(errors(&json!({"type":["string","null"]}), json!(null)).is_empty());
    let schema = json!({"items":{"type":"string"}});
    let many = Value::Array(vec![json!(1); 100]);
    assert_eq!(errors(&schema, many).len(), MAX_ERRORS);
}

#[test]
fn schemas_outside_the_subset_are_refused() {
    assert!(check_schema(&json!([1])).is_err());
    assert!(check_schema(&json!({"oneOf": []})).is_err());
    assert!(check_schema(&json!({"properties":{"a":{"pattern":"x"}}})).is_err());
    assert!(check_schema(&json!({"type":"thing"})).is_err());
    assert!(check_schema(&json!({"required":"a"})).is_err());
    assert!(check_schema(&json!({"title":"free text keys are fine"})).is_ok());
}
