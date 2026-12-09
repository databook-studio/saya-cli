//! The structured final answer of `saya -p --json-schema`: reading the schema,
//! the instruction the turn carries, extracting the answer's JSON, and the
//! result fields a validation settles.

use super::json_schema::{MAX_ERRORS, check_schema, validate};
use serde_json::{Value, json};
use std::io::Read as _;

/// The most bytes a schema may take, from a file or inline.
pub const MAX_SCHEMA_BYTES: usize = 64 * 1024;
/// The most characters of validation errors a repair turn quotes.
const MAX_REPAIR_ERROR_CHARS: usize = 1500;
/// The process code of a final answer that still does not match the schema.
pub const SCHEMA_EXIT_CODE: i32 = 7;
/// The result subtype of that outcome.
pub const SCHEMA_SUBTYPE: &str = "error_structured_output";

/// A schema that passed the up-front check.
#[derive(Debug, Clone)]
pub struct StructuredSchema {
    schema: Value,
}

impl StructuredSchema {
    /// Reads `source`: inline JSON when it starts with `{` or `[`, else a file
    /// path. Bounded, parsed, and checked; any refusal is a usage error.
    pub fn load(source: &str) -> Result<Self, String> {
        let trimmed = source.trim_start();
        let text = if trimmed.starts_with('{') || trimmed.starts_with('[') {
            if source.len() > MAX_SCHEMA_BYTES {
                return Err(too_large());
            }
            source.to_owned()
        } else {
            let file = std::fs::File::open(source)
                .map_err(|error| format!("`--json-schema` could not read `{source}`: {error}"))?;
            let mut text = String::new();
            file.take(MAX_SCHEMA_BYTES as u64 + 1)
                .read_to_string(&mut text)
                .map_err(|error| format!("`--json-schema` could not read `{source}`: {error}"))?;
            if text.len() > MAX_SCHEMA_BYTES {
                return Err(too_large());
            }
            text
        };
        let schema: Value = serde_json::from_str(&text)
            .map_err(|error| format!("`--json-schema` is not valid JSON: {error}"))?;
        check_schema(&schema).map_err(|error| format!("`--json-schema` refused: {error}"))?;
        Ok(Self { schema })
    }

    /// The task with the instruction appended. Only called when the flag is
    /// stated, so a run without it sends the task unchanged.
    pub fn task_with_instruction(&self, task: &str) -> String {
        format!(
            "{task}\n\nFinish with a final answer that is a single JSON value matching this \
             JSON Schema, and nothing else:\n{}",
            self.schema
        )
    }

    /// The message of the one repair turn: the bounded errors, quoted.
    pub fn repair_message(&self, errors: &[String]) -> String {
        let mut quoted: String = errors.join("\n");
        if quoted.chars().count() > MAX_REPAIR_ERROR_CHARS {
            quoted = quoted
                .chars()
                .take(MAX_REPAIR_ERROR_CHARS)
                .collect::<String>()
                + "…";
        }
        format!(
            "Your final answer did not match the JSON Schema:\n{quoted}\n\nReply with a \
             corrected final answer: a single JSON value matching the schema, and nothing else."
        )
    }

    /// The JSON the answer holds, validated; or the errors that say why not.
    pub fn check(&self, answer: &str) -> Result<Value, Vec<String>> {
        let value = extract(answer).map_err(|error| vec![error])?;
        let errors = validate(&self.schema, &value);
        if errors.is_empty() {
            Ok(value)
        } else {
            Err(errors)
        }
    }
}

fn too_large() -> String {
    format!("`--json-schema` is larger than {MAX_SCHEMA_BYTES} bytes")
}

/// The whole answer as JSON, or the one fenced block it holds.
fn extract(answer: &str) -> Result<Value, String> {
    let trimmed = answer.trim();
    if let Ok(value) = serde_json::from_str(trimmed) {
        return Ok(value);
    }
    let mut blocks = Vec::new();
    let mut rest = trimmed;
    while let Some(open) = rest.find("```") {
        let after = &rest[open + 3..];
        let Some(close) = after.find("```") else {
            break;
        };
        let block = &after[..close];
        let body = block.split_once('\n').map_or("", |(_, body)| body);
        if block.lines().next().is_some_and(|tag| {
            let tag = tag.trim();
            tag.is_empty() || tag.eq_ignore_ascii_case("json")
        }) {
            blocks.push(body);
        }
        rest = &after[close + 3..];
    }
    match blocks.as_slice() {
        [one] => serde_json::from_str(one.trim())
            .map_err(|error| format!("the fenced block is not valid JSON: {error}")),
        [] => Err("the final answer is not a single JSON value".to_owned()),
        _ => Err("the final answer holds more than one JSON block".to_owned()),
    }
}

/// Settles the result object: a match states `structured`; a mismatch is the
/// distinct failure with its errors. `text` prints the JSON value only.
pub fn settle(value: &mut Value, outcome: &Result<Value, Vec<String>>, text: bool) -> i32 {
    let Some(object) = value.as_object_mut() else {
        return 0;
    };
    match outcome {
        Ok(structured) => {
            object.insert("structured".into(), structured.clone());
            if text {
                object.insert("result".into(), Value::String(structured.to_string()));
            }
            object["exit_code"].as_i64().map_or(0, |code| code as i32)
        }
        Err(errors) => {
            let errors: Vec<&String> = errors.iter().take(MAX_ERRORS).collect();
            let message = format!(
                "the final answer did not match the schema: {}",
                errors.first().map_or("", |first| first.as_str())
            );
            object.insert("structured".into(), Value::Null);
            object.insert("structured_errors".into(), json!(errors));
            object.insert("subtype".into(), json!(SCHEMA_SUBTYPE));
            object.insert("is_error".into(), json!(true));
            object.insert("exit_code".into(), json!(SCHEMA_EXIT_CODE));
            object.insert("failure_class".into(), json!("structured_output"));
            object.insert(
                "failure".into(),
                json!({"class": "structured_output", "message": message}),
            );
            if text {
                object.insert("result".into(), Value::Null);
            }
            SCHEMA_EXIT_CODE
        }
    }
}

#[cfg(test)]
#[path = "oneshot_structured_tests.rs"]
mod oneshot_structured_tests;
