//! `remember`: check the quoted words are the person's own and the mode
//! allows a write, then put the line in `MEMORY.md`.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{
    ApprovalPolicy, LocalStateEffect, ToolConcurrency, ToolDefinition, ToolEffect, ToolError,
    ToolExecutor,
};
use saya_store::{MemoryScope, SqliteStateStore};
use serde_json::{Value, json};

use super::TypedWords;
use super::typed::{Unfit, long_enough};
use crate::agent::tools::shell_policy::ModeCell;

/// The tool's name.
pub(crate) const NAME: &str = "remember";

pub(super) fn definition() -> ToolDefinition {
    ToolDefinition {
        name: NAME.into(),
        description: "Save a lasting choice or preference the user stated. Not task facts, \
                      secrets or permissions."
            .into(),
        read_only: false,
        parameters: json!({
            "type": "object",
            "properties": {
                "text": {"type": "string", "description": "One short line, in the user's words"},
                "user_words": {"type": "string", "description": "Exact words the user wrote"},
                "everywhere": {"type": "boolean", "description": "All projects, not only this one"},
                "replaces": {"type": "string", "description": "Text of the line this replaces"}
            },
            "required": ["text", "user_words"],
            "additionalProperties": false
        }),
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: LocalStateEffect::WriteSession,
        },
        concurrency: ToolConcurrency::Serial,
        completion: Some("remembered".into()),
    }
}

pub(super) struct RememberTool {
    pub(super) typed: Arc<TypedWords>,
    pub(super) state: SqliteStateStore,
    pub(super) root: Option<PathBuf>,
    pub(super) mode: ModeCell,
}

fn refused(reason: impl std::fmt::Display) -> ToolError {
    ToolError::Runner(format!("nothing was saved: {reason}"))
}

fn text<'a>(arguments: &'a Value, key: &str) -> Result<Option<&'a str>, ToolError> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(refused(format!("`{key}` must be a string"))),
    }
}

impl RememberTool {
    /// Plan mode reads only, yet keeping a choice the person stated is allowed.
    fn mode_allows(&self) -> Result<(), ToolError> {
        match self.mode.get() {
            ApprovalPolicy::Never => Err(refused("this session's mode is `never`")),
            ApprovalPolicy::ReadOnly if !self.mode.planning() => {
                Err(refused("this session is read-only"))
            }
            _ => Ok(()),
        }
    }

    async fn run(&self, name: &str, arguments: Value) -> Result<Value, ToolError> {
        if name != NAME {
            return Err(ToolError::UnsupportedTool);
        }
        let Some(map) = arguments.as_object() else {
            return Err(ToolError::ArgumentsNotObject);
        };
        if map
            .keys()
            .any(|key| !["text", "user_words", "everywhere", "replaces"].contains(&key.as_str()))
        {
            return Err(ToolError::UnsupportedProperty);
        }
        self.typed.note_saved(None);
        self.mode_allows()?;
        let line = text(&arguments, "text")?.ok_or_else(|| refused("`text` is required"))?;
        let quote = text(&arguments, "user_words")?.unwrap_or_default();
        let sources = self.typed.found(quote);
        if sources.is_empty() {
            return Err(refused(match long_enough(quote) {
                true => "`user_words` is not something the user typed in this session",
                false => "`user_words` must be at least 3 words or 12 characters the user typed",
            }));
        }
        let fits: Vec<_> = sources.iter().map(|found| found.carries(line)).collect();
        if !fits.contains(&Ok(())) {
            return Err(refused(match fits.contains(&Err(Unfit::Polarity)) {
                true => "keep the user's own yes or no in `text`",
                false => "`text` must use the user's own wording",
            }));
        }
        let everywhere = match arguments.get("everywhere") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(everywhere)) => *everywhere,
            Some(_) => return Err(refused("`everywhere` must be true or false")),
        };
        let scope = match &self.root {
            _ if everywhere => MemoryScope::Everywhere,
            Some(root) => {
                crate::memory::adopt(&self.state, root).await;
                crate::memory::project_scope(root)
            }
            None => return Err(refused("there is no project folder here; set `everywhere`")),
        };
        let (line, target) = (line.to_owned(), scope.clone());
        let replaces = text(&arguments, "replaces")?.map(str::to_owned);
        let added = crate::memory::off_thread(&self.state, move |file| {
            file.add(&target, &line, replaces.as_deref())
        })
        .await
        .map_err(refused)?;
        self.typed.note_saved(Some(added.clone()));
        let said = match added.added {
            true => "Remembered",
            false => "Already remembered",
        };
        let place = match scope {
            MemoryScope::Everywhere => "everywhere",
            MemoryScope::Project(_) => "this project",
        };
        Ok(Value::String(format!(
            "{said}: {} ({place})",
            added.item.text
        )))
    }
}

#[async_trait]
impl ToolExecutor for RememberTool {
    async fn execute(&self, name: &str, arguments: Value) -> Result<Value, ToolError> {
        self.run(name, arguments).await
    }
}
