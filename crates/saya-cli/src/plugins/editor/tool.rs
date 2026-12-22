//! `insert_into_editor`: validate the model's arguments, ask the host once,
//! report its answer plainly.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{
    LocalStateEffect, ToolConcurrency, ToolDefinition, ToolEffect, ToolError, ToolExecutionContext,
    ToolExecutor,
};
use serde_json::{Map, Value, json};

use crate::chat::EditorHost;
use crate::chat::editor::{Insertion, Target};

/// The tool's name.
pub(crate) const NAME: &str = "insert_into_editor";

/// What the tool tells the model (and, through the report, the host's UI) when
/// the editor applied the text, and when it declined.
pub(crate) const APPLIED_NOTE: &str = "the editor inserted the text";
pub(crate) const DECLINED_NOTE: &str = "the editor declined to insert the text";

/// The most text one insertion carries, in bytes.
pub(crate) const MAX_TEXT_BYTES: usize = 64 * 1024;
/// The longest language hint, in characters.
const MAX_LANGUAGE_CHARS: usize = 32;
/// How long the host has to answer before the call is a failure.
const WAIT: Duration = Duration::from_secs(60);

/// The tool as the model is offered it. Short on purpose: these bytes ride
/// every request of a session whose host can take text.
pub(crate) fn definition() -> ToolDefinition {
    ToolDefinition {
        name: NAME.into(),
        description: "Ask the user's editor to insert text, such as SQL, at the cursor or in a \
                      new cell. Nothing runs. The editor decides and answers applied or declined."
            .into(),
        read_only: true,
        parameters: json!({
            "type": "object",
            "properties": {
                "text": {"type": "string"},
                "language": {"type": "string"},
                "target": {"type": "string", "enum": Target::NAMES}
            },
            "required": ["text"],
            "additionalProperties": false
        }),
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: LocalStateEffect::None,
        },
        concurrency: ToolConcurrency::Serial,
        completion: Some("editor asked".into()),
    }
}

pub(super) struct InsertTool {
    host: Arc<dyn EditorHost>,
    wait: Duration,
}

impl InsertTool {
    pub(super) fn new(host: Arc<dyn EditorHost>) -> Self {
        Self { host, wait: WAIT }
    }

    #[cfg(test)]
    pub(super) fn waiting(host: Arc<dyn EditorHost>, wait: Duration) -> Self {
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
        let insertion = insertion(&arguments)?;
        let asked = tokio::time::timeout(self.wait, self.host.insert(insertion));
        let answer = match context {
            Some(context) => tokio::select! {
                answer = asked => answer,
                () = context.cancellation.cancelled() => {
                    return Err(failed("the turn was cancelled before the editor answered"));
                }
            },
            None => asked.await,
        };
        match answer {
            Err(_) => Err(failed(&format!(
                "the editor did not answer within {} seconds",
                self.wait.as_secs()
            ))),
            Ok(Err(reason)) => Err(failed(&reason)),
            // Plain text, so the host's UI is shown the same words the model reads.
            Ok(Ok(true)) => Ok(Value::String(APPLIED_NOTE.to_owned())),
            Ok(Ok(false)) => Ok(Value::String(format!(
                "{DECLINED_NOTE}; nothing was changed"
            ))),
        }
    }
}

#[async_trait]
impl ToolExecutor for InsertTool {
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
    ToolError::Runner(format!("the editor could not insert the text: {reason}"))
}

fn invalid(reason: &str) -> ToolError {
    ToolError::Runner(format!("invalid tool arguments: {reason}"))
}

/// The insertion the arguments state, or why they do not.
fn insertion(arguments: &Value) -> Result<Insertion, ToolError> {
    let Value::Object(arguments) = arguments else {
        return Err(ToolError::ArgumentsNotObject);
    };
    if arguments
        .keys()
        .any(|key| !["text", "language", "target"].contains(&key.as_str()))
    {
        return Err(ToolError::UnsupportedProperty);
    }
    let text = string(arguments, "text")?.ok_or_else(|| invalid("`text` is required"))?;
    if text.len() > MAX_TEXT_BYTES {
        return Err(invalid(&format!("`text` is over {MAX_TEXT_BYTES} bytes")));
    }
    let language = string(arguments, "language")?
        .map(|language| {
            let fits = !language.is_empty()
                && language.chars().count() <= MAX_LANGUAGE_CHARS
                && language
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_+.#-".contains(c));
            if fits {
                Ok(language.to_owned())
            } else {
                Err(invalid("`language` is a short name such as `sql`"))
            }
        })
        .transpose()?;
    let target = match string(arguments, "target")? {
        None => Target::Cursor,
        Some(name) => {
            Target::parse(name).ok_or_else(|| invalid("`target` is `cursor` or `newCell`"))?
        }
    };
    Ok(Insertion {
        text: text.to_owned(),
        language,
        target,
    })
}

fn string<'a>(arguments: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, ToolError> {
    match arguments.get(key) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(invalid(&format!("`{key}` must be a string"))),
    }
}
