//! A small JSON Schema validator for the subset `saya -p --json-schema`
//! documents: `type`, `properties`, `required`, `items`, `enum`,
//! `additionalProperties`, `minimum`/`maximum`, `minLength`/`maxLength`.
//!
//! The schema is checked once up front ([`check_schema`]); a keyword outside
//! the subset that would change what matches is refused rather than ignored,
//! so a schema never validates more loosely than it reads. Errors are bounded
//! in count and length.

use serde_json::Value;

/// The most errors a validation reports.
pub const MAX_ERRORS: usize = 20;
/// The longest one error sentence, in characters.
const MAX_ERROR_CHARS: usize = 200;
/// The deepest schema nesting accepted.
const MAX_DEPTH: usize = 32;

/// Keywords that change what matches but are outside the subset.
const REFUSED: &[&str] = &[
    "$ref",
    "oneOf",
    "anyOf",
    "allOf",
    "not",
    "if",
    "then",
    "else",
    "pattern",
    "patternProperties",
    "format",
    "const",
    "minItems",
    "maxItems",
    "uniqueItems",
    "multipleOf",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "dependencies",
    "dependentRequired",
    "propertyNames",
    "prefixItems",
    "contains",
];

const TYPES: &[&str] = &[
    "null", "boolean", "object", "array", "number", "integer", "string",
];

/// Refuses a schema that is not an object, nests too deep, or states a
/// keyword outside the supported subset or with the wrong shape.
pub fn check_schema(schema: &Value) -> Result<(), String> {
    if !schema.is_object() {
        return Err("the schema must be a JSON object".to_owned());
    }
    check_node(schema, "$", 0)
}

fn check_node(schema: &Value, path: &str, depth: usize) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!("{path}: the schema nests deeper than {MAX_DEPTH}"));
    }
    let Some(object) = schema.as_object() else {
        // `true` / `false` subschemas are only meaningful as additionalProperties.
        return Err(format!("{path}: a subschema must be a JSON object"));
    };
    if let Some(keyword) = REFUSED
        .iter()
        .find(|keyword| object.contains_key(**keyword))
    {
        return Err(format!(
            "{path}: `{keyword}` is outside the supported subset (type, properties, required, \
             items, enum, additionalProperties, minimum, maximum, minLength, maxLength)"
        ));
    }
    if let Some(declared) = object.get("type") {
        let names: Vec<&Value> = match declared {
            Value::Array(items) => items.iter().collect(),
            single => vec![single],
        };
        for name in names {
            if !name.as_str().is_some_and(|name| TYPES.contains(&name)) {
                return Err(format!("{path}: `type` names an unknown type: {name}"));
            }
        }
    }
    for (keyword, shape) in [("required", "array"), ("enum", "array")] {
        if object.get(keyword).is_some_and(|value| !value.is_array()) {
            return Err(format!("{path}: `{keyword}` must be an {shape}"));
        }
    }
    if object
        .get("required")
        .and_then(Value::as_array)
        .is_some_and(|names| names.iter().any(|name| !name.is_string()))
    {
        return Err(format!("{path}: `required` must list property names"));
    }
    for keyword in ["minimum", "maximum", "minLength", "maxLength"] {
        if object.get(keyword).is_some_and(|value| !value.is_number()) {
            return Err(format!("{path}: `{keyword}` must be a number"));
        }
    }
    match object.get("properties") {
        None => {}
        Some(Value::Object(properties)) => {
            for (name, child) in properties {
                check_node(child, &format!("{path}.{name}"), depth + 1)?;
            }
        }
        Some(_) => return Err(format!("{path}: `properties` must be an object")),
    }
    if let Some(items) = object.get("items") {
        check_node(items, &format!("{path}[]"), depth + 1)?;
    }
    match object.get("additionalProperties") {
        None | Some(Value::Bool(_)) => Ok(()),
        Some(child @ Value::Object(_)) => check_node(child, &format!("{path}.*"), depth + 1),
        Some(_) => Err(format!(
            "{path}: `additionalProperties` must be a boolean or an object"
        )),
    }
}

/// Every way `value` fails `schema`, bounded to [`MAX_ERRORS`] sentences. An
/// empty list means it matches. The schema must have passed [`check_schema`].
pub fn validate(schema: &Value, value: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    walk(schema, value, "$", &mut errors);
    errors
}

fn push(errors: &mut Vec<String>, path: &str, message: String) {
    if errors.len() < MAX_ERRORS {
        let mut line = format!("{path}: {message}");
        if line.chars().count() > MAX_ERROR_CHARS {
            line = line.chars().take(MAX_ERROR_CHARS - 1).collect::<String>() + "…";
        }
        errors.push(line);
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn has_type(value: &Value, name: &str) -> bool {
    match name {
        "integer" => value
            .as_f64()
            .is_some_and(|number| value.is_number() && number.fract() == 0.0),
        other => kind(value) == other,
    }
}

fn walk(schema: &Value, value: &Value, path: &str, errors: &mut Vec<String>) {
    let Some(rules) = schema.as_object() else {
        return;
    };
    if let Some(declared) = rules.get("type") {
        let names: Vec<&str> = match declared {
            Value::Array(items) => items.iter().filter_map(Value::as_str).collect(),
            single => single.as_str().into_iter().collect(),
        };
        if !names.iter().any(|name| has_type(value, name)) {
            push(
                errors,
                path,
                format!("expected {}, found {}", names.join(" or "), kind(value)),
            );
            return;
        }
    }
    if let Some(allowed) = rules.get("enum").and_then(Value::as_array)
        && !allowed.contains(value)
    {
        push(errors, path, "is not one of the allowed values".to_owned());
    }
    if let Some(number) = value.as_f64().filter(|_| value.is_number()) {
        if let Some(min) = rules.get("minimum").and_then(Value::as_f64)
            && number < min
        {
            push(errors, path, format!("{number} is below the minimum {min}"));
        }
        if let Some(max) = rules.get("maximum").and_then(Value::as_f64)
            && number > max
        {
            push(errors, path, format!("{number} is above the maximum {max}"));
        }
    }
    if let Some(text) = value.as_str() {
        let length = text.chars().count() as f64;
        if let Some(min) = rules.get("minLength").and_then(Value::as_f64)
            && length < min
        {
            push(errors, path, format!("is shorter than {min} characters"));
        }
        if let Some(max) = rules.get("maxLength").and_then(Value::as_f64)
            && length > max
        {
            push(errors, path, format!("is longer than {max} characters"));
        }
    }
    if let Some(items) = value.as_array()
        && let Some(item_schema) = rules.get("items")
    {
        for (index, item) in items.iter().enumerate() {
            walk(item_schema, item, &format!("{path}[{index}]"), errors);
        }
    }
    if let Some(object) = value.as_object() {
        walk_object(rules, object, path, errors);
    }
}

fn walk_object(
    rules: &serde_json::Map<String, Value>,
    object: &serde_json::Map<String, Value>,
    path: &str,
    errors: &mut Vec<String>,
) {
    for name in rules
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if !object.contains_key(name) {
            push(errors, path, format!("missing required property `{name}`"));
        }
    }
    let properties = rules.get("properties").and_then(Value::as_object);
    for (name, child) in object {
        let child_path = format!("{path}.{name}");
        match properties.and_then(|known| known.get(name)) {
            Some(schema) => walk(schema, child, &child_path, errors),
            None => match rules.get("additionalProperties") {
                Some(Value::Bool(false)) => {
                    push(errors, &child_path, "is not an allowed property".to_owned());
                }
                Some(schema @ Value::Object(_)) => walk(schema, child, &child_path, errors),
                _ => {}
            },
        }
    }
}

#[cfg(test)]
#[path = "json_schema_tests.rs"]
mod json_schema_tests;
