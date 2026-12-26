//! `read_attachment`: a bounded range of pages of a held document.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{
    LocalStateEffect, ToolConcurrency, ToolDefinition, ToolEffect, ToolError, ToolExecutor,
};
use serde_json::{Value, json};

use crate::documents::shelf::Shelf;
use crate::documents::show::{From, show};

pub(crate) const NAME: &str = "read_attachment";

/// The most bytes one call returns.
pub(super) const MAX_RESULT_BYTES: usize = 16 * 1024;

pub(super) fn definition() -> ToolDefinition {
    ToolDefinition {
        name: NAME.into(),
        description: "Read more pages of a document attached to this chat.".into(),
        read_only: true,
        parameters: json!({
            "type": "object",
            "properties": {
                "document": {"type": "integer", "minimum": 1},
                "first_page": {"type": "integer", "minimum": 1},
                "last_page": {"type": "integer", "minimum": 1},
                "skip": {"type": "integer", "minimum": 0,
                         "description": "Characters of first_page to pass over, when it was cut."}
            },
            "required": ["document", "first_page"],
            "additionalProperties": false
        }),
        // It reads the chat's own memory, so it works in every mode and asks
        // no approval.
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: LocalStateEffect::None,
        },
        concurrency: ToolConcurrency::Concurrent,
        completion: Some("pages read".into()),
    }
}

pub(super) struct AttachmentTool {
    shelf: Arc<Shelf>,
}

impl AttachmentTool {
    pub(super) fn new(shelf: Arc<Shelf>) -> Self {
        Self { shelf }
    }

    fn read(&self, arguments: &Value) -> Result<Value, ToolError> {
        let stated = arguments.as_object().ok_or(ToolError::ArgumentsNotObject)?;
        const KNOWN: [&str; 4] = ["document", "first_page", "last_page", "skip"];
        if stated.keys().any(|key| !KNOWN.contains(&key.as_str())) {
            return Err(ToolError::UnsupportedProperty);
        }
        // A null is a field left out, as some providers send every property.
        let number = |key: &str| match stated.get(key).filter(|value| !value.is_null()) {
            None => Ok(None),
            Some(value) => value
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .map(Some)
                .ok_or_else(|| refuse(format!("`{key}` is a whole number"))),
        };
        let wanted = number("document")?.ok_or_else(|| refuse("`document` is required".into()))?;
        let first =
            number("first_page")?.ok_or_else(|| refuse("`first_page` is required".into()))?;
        let last = number("last_page")?.unwrap_or(first);
        let skip = number("skip")?.unwrap_or(0);
        let held = u32::try_from(wanted)
            .ok()
            .and_then(|id| self.shelf.get(id))
            .ok_or_else(|| refuse(self.not_held(wanted)))?;
        let pages = held.document.pages.len();
        if first == 0 || first > pages {
            return Err(refuse(format!("document {wanted} has pages 1 to {pages}")));
        }
        if last < first {
            return Err(refuse("`last_page` comes before `first_page`".into()));
        }
        let from = From { page: first, skip };
        Ok(Value::String(
            show(&held, from, last, MAX_RESULT_BYTES).block,
        ))
    }

    fn not_held(&self, wanted: usize) -> String {
        let held: Vec<String> = (self.shelf.all().iter())
            .map(|held| held.id.to_string())
            .collect();
        format!(
            "document {wanted} is not held by this chat; it holds: {}. A document is held while \
             its chat is open: the person can attach it again",
            held.join(", ")
        )
    }
}

fn refuse(why: String) -> ToolError {
    ToolError::Runner(why)
}

#[async_trait]
impl ToolExecutor for AttachmentTool {
    async fn execute(&self, name: &str, arguments: Value) -> Result<Value, ToolError> {
        if name != NAME {
            return Err(ToolError::UnsupportedTool);
        }
        self.read(&arguments)
    }
}
