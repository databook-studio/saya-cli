//! `ask_user`: validate the model's arguments, ask the host once, hand the
//! person's words back.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{
    LocalStateEffect, ToolConcurrency, ToolDefinition, ToolEffect, ToolError, ToolExecutionContext,
    ToolExecutor,
};
use serde_json::{Map, Value, json};

use crate::chat::AskHost;
use crate::chat::ask::{Answered, AskOption, MAX_OPTIONS, MAX_QUESTION_CHARS, UserQuestion};

/// The tool's name.
pub(crate) const NAME: &str = "ask_user";

/// What the model reads when the person dismissed the question.
pub(crate) const CANCELLED_NOTE: &str = "the user cancelled the question";

/// The longest label and description, in characters.
const MAX_LABEL_CHARS: usize = 100;
const MAX_DESCRIPTION_CHARS: usize = 300;
/// The most of an answer the model reads, in bytes.
const MAX_ANSWER_BYTES: usize = 8 * 1024;
/// How long a person has to answer before the call is a failure.
const WAIT: Duration = Duration::from_secs(15 * 60);

/// The tool as the model is offered it. Short on purpose: these bytes ride
/// every request of a session whose host can ask.
pub(crate) fn definition() -> ToolDefinition {
    ToolDefinition {
        name: NAME.into(),
        description: "Ask the user a question and wait for the answer, with up to six options. \
                      Use it when a choice is theirs to make. Returns their words or cancelled."
            .into(),
        read_only: true,
        parameters: json!({
            "type": "object",
            "properties": {
                "question": {"type": "string", "maxLength": MAX_QUESTION_CHARS},
                "options": {
                    "type": "array",
                    "maxItems": MAX_OPTIONS,
                    "items": {
                        "type": "object",
                        "properties": {
                            "label": {"type": "string"},
                            "description": {"type": "string"}
                        },
                        "required": ["label"],
                        "additionalProperties": false
                    }
                },
                "allowFreeText": {"type": "boolean"}
            },
            "required": ["question"],
            "additionalProperties": false
        }),
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: LocalStateEffect::None,
        },
        concurrency: ToolConcurrency::Serial,
        completion: Some("user asked".into()),
    }
}

pub(super) struct AskTool {
    host: Arc<dyn AskHost>,
    wait: Duration,
}

impl AskTool {
    pub(super) fn new(host: Arc<dyn AskHost>) -> Self {
        Self { host, wait: WAIT }
    }

    #[cfg(test)]
    pub(super) fn waiting(host: Arc<dyn AskHost>, wait: Duration) -> Self {
        Self { host, wait }
    }

    async fn run(
        &self,
        name: &str,
        arguments: Value,
        context: Option<&ToolExecutionContext>,
    ) -> Result<Value, ToolError> {
        if name != NAME {
            return Err(ToolError::UnsupportedTool);
        }
        let question = question(&arguments)?;
        let asked = tokio::time::timeout(self.wait, self.host.ask(question));
        let answer = match context {
            Some(context) => tokio::select! {
                answer = asked => answer,
                () = context.cancellation.cancelled() => {
                    return Err(failed("the turn was cancelled before the user answered"));
                }
            },
            None => asked.await,
        };
        match answer {
            Err(_) => Err(failed(&format!(
                "the user did not answer within {} seconds",
                self.wait.as_secs()
            ))),
            Ok(Err(reason)) => Err(failed(&reason)),
            Ok(Ok(Answered::Cancelled)) => Ok(Value::String(CANCELLED_NOTE.to_owned())),
            Ok(Ok(Answered::Text(words))) => Ok(Value::String(format!(
                "the user answered: {}",
                bounded(&words)
            ))),
        }
    }
}

#[async_trait]
impl ToolExecutor for AskTool {
    async fn execute(&self, name: &str, arguments: Value) -> Result<Value, ToolError> {
        self.run(name, arguments, None).await
    }

    async fn execute_with_context(
        &self,
        name: &str,
        arguments: Value,
        context: ToolExecutionContext,
    ) -> Result<Value, ToolError> {
        self.run(name, arguments, Some(&context)).await
    }
}

fn failed(reason: &str) -> ToolError {
    ToolError::Runner(format!("could not ask the user: {reason}"))
}

fn invalid(reason: &str) -> ToolError {
    ToolError::Runner(format!("invalid tool arguments: {reason}"))
}

/// The answer cut to its bound, on a character boundary.
fn bounded(words: &str) -> &str {
    let mut end = words.len().min(MAX_ANSWER_BYTES);
    while !words.is_char_boundary(end) {
        end -= 1;
    }
    &words[..end]
}

/// The question the arguments state, or why they do not.
fn question(arguments: &Value) -> Result<UserQuestion, ToolError> {
    let Value::Object(arguments) = arguments else {
        return Err(ToolError::ArgumentsNotObject);
    };
    if arguments
        .keys()
        .any(|key| !["question", "options", "allowFreeText"].contains(&key.as_str()))
    {
        return Err(ToolError::UnsupportedProperty);
    }
    let text = match arguments.get("question") {
        Some(Value::String(text)) if !text.trim().is_empty() => text,
        Some(Value::String(_)) | None => return Err(invalid("`question` is required")),
        Some(_) => return Err(invalid("`question` must be a string")),
    };
    if text.chars().count() > MAX_QUESTION_CHARS {
        return Err(invalid(&format!(
            "`question` is over {MAX_QUESTION_CHARS} characters"
        )));
    }
    let options = match arguments.get("options") {
        None => Vec::new(),
        Some(Value::Array(rows)) => options(rows)?,
        Some(_) => return Err(invalid("`options` must be an array")),
    };
    let allow_free_text = match arguments.get("allowFreeText") {
        None => true,
        Some(Value::Bool(allowed)) => *allowed,
        Some(_) => return Err(invalid("`allowFreeText` must be a boolean")),
    };
    if !allow_free_text && options.is_empty() {
        return Err(invalid(
            "without free text the user needs options to pick from",
        ));
    }
    Ok(UserQuestion {
        question: text.clone(),
        options,
        allow_free_text,
    })
}

fn options(rows: &[Value]) -> Result<Vec<AskOption>, ToolError> {
    if rows.len() > MAX_OPTIONS {
        return Err(invalid(&format!("at most {MAX_OPTIONS} `options`")));
    }
    rows.iter()
        .map(|row| {
            let Value::Object(row) = row else {
                return Err(invalid("each option is an object with a `label`"));
            };
            if row
                .keys()
                .any(|key| !["label", "description"].contains(&key.as_str()))
            {
                return Err(ToolError::UnsupportedProperty);
            }
            let label = text(row, "label", MAX_LABEL_CHARS)?
                .filter(|label| !label.trim().is_empty())
                .ok_or_else(|| invalid("each option needs a `label`"))?;
            let description = text(row, "description", MAX_DESCRIPTION_CHARS)?.unwrap_or_default();
            Ok(AskOption { label, description })
        })
        .collect()
}

fn text(row: &Map<String, Value>, key: &str, limit: usize) -> Result<Option<String>, ToolError> {
    match row.get(key) {
        None => Ok(None),
        Some(Value::String(text)) if text.chars().count() <= limit => Ok(Some(text.clone())),
        Some(Value::String(_)) => Err(invalid(&format!("`{key}` is over {limit} characters"))),
        Some(_) => Err(invalid(&format!("`{key}` must be a string"))),
    }
}
