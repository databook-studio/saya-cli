//! `create_document`: a new Word, Excel or PowerPoint file in the workspace.
//!
//! The model writes plain content and the file is made from it here. It is
//! written the way `write` creates a file: contained in the workspace, recorded
//! for undo, and never over something that is there. A file that exists cannot
//! be changed by it, so nobody's document is replaced by a plainer one.

use saya_agent::{LocalStateEffect, ToolConcurrency, ToolDefinition, ToolEffect, ToolError};
use saya_harness::HarnessError;
use saya_harness::workspace::Workspace;
use saya_types::EditSource;
use serde_json::{Map, Value, json};

use super::super::DatabaseTools;
use super::checkpoint::{Capture, RefusalClass};
use super::edit::hex_digest;
use super::redaction_guard;
use super::write::WORKSPACE_WRITE_MAX_BYTES;
use crate::documents::writer::{Kind, make};

pub(crate) const NAME: &str = "create_document";

const EXISTS: &str = "a file of this name exists, and changing an existing document is not \
    possible yet: use another name, or ask the person";
const OTHER_KIND: &str = "the name must end in .docx, .xlsx or .pptx";

pub(in crate::agent::tools) fn definition() -> ToolDefinition {
    ToolDefinition {
        name: NAME.into(),
        description:
            "Make a new Word, Excel or PowerPoint file; it cannot change an existing one. \
            `content` is Markdown. .pptx: each `#` or `##` heading starts a slide, and text after \
            `Notes:` is its notes. .xlsx: `# name` starts a sheet and each table line is one row, \
            the first being row 1."
                .into(),
        read_only: false,
        parameters: json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "path": {"type": "string"},
                "content": {"type": "string"},
                "formulas": {
                    "type": "boolean",
                    "description": "xlsx: cells that start with = are formulas; `{0.0%}` after one is its format."
                }
            },
            "required": ["path", "content"]
        }),
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: LocalStateEffect::WriteWorkspace,
        },
        concurrency: ToolConcurrency::Serial,
        completion: Some("document created".into()),
    }
}

/// Moves it behind every other tool of a list that has it: a list that is
/// first asked for it later grows at its end only.
pub(crate) fn last(tools: &mut Vec<ToolDefinition>) {
    if let Some(at) = tools.iter().position(|tool| tool.name == NAME) {
        let definition = tools.remove(at);
        tools.push(definition);
    }
}

pub(super) fn validate_arguments(stated: &Map<String, Value>) -> Result<(), ToolError> {
    if stated
        .keys()
        .any(|key| !matches!(key.as_str(), "path" | "content" | "formulas"))
    {
        return Err(ToolError::UnsupportedProperty);
    }
    if !stated.get("path").is_some_and(Value::is_string) {
        return Err(ToolError::PathNotString);
    }
    if !stated.get("content").is_some_and(Value::is_string) {
        return Err(ToolError::ContentNotString);
    }
    match stated.get("formulas") {
        None | Some(Value::Null | Value::Bool(_)) => Ok(()),
        Some(_) => Err(refuse("`formulas` is true or false".into())),
    }
}

fn refuse(why: String) -> ToolError {
    ToolError::WorkspaceWrite(why)
}

/// The kind of the document `path` names, or why none can be made there.
pub(super) fn refused(workspace: &Workspace, path: &str) -> Result<Kind, ToolError> {
    let kind = Kind::of(path).ok_or_else(|| refuse(OTHER_KIND.into()))?;
    if workspace.read(path, 0).is_ok() {
        return Err(refuse(EXISTS.into()));
    }
    Ok(kind)
}

impl DatabaseTools {
    pub(super) fn workspace_create_document(&self, arguments: &Value) -> Result<Value, ToolError> {
        let text = |key: &str| arguments.get(key).and_then(Value::as_str);
        let path = text("path").ok_or(ToolError::PathNotString)?;
        let content = text("content").ok_or(ToolError::ContentNotString)?;
        let formulas = arguments.get("formulas").and_then(Value::as_bool) == Some(true);
        let workspace = self
            .workspace
            .as_ref()
            .ok_or(ToolError::WorkspaceUnavailable)?;
        if content.len() > WORKSPACE_WRITE_MAX_BYTES {
            return Err(ToolError::WorkspaceWriteTooLarge {
                limit: WORKSPACE_WRITE_MAX_BYTES,
            });
        }
        // Looked at before the work; the write itself is what holds it.
        let kind = refused(workspace, path)?;
        // A masked value must not be written where the real one belongs.
        redaction_guard::refuse_marker_growth(path, 0, content.as_bytes(), refuse)?;
        let made = make(kind, content, formulas).map_err(refuse)?;
        let (digest, size) = (hex_digest(&made.bytes), made.bytes.len() as u64);

        let recorder = (self.checkpoints.as_ref()).filter(|recorder| recorder.active());
        let capture =
            recorder.map(|recorder| recorder.begin(path, EditSource::WorkspaceWrite, None));
        if let Some(text) = capture.as_ref().and_then(Capture::refused_text) {
            return Err(refuse(text.to_owned()));
        }
        if let Err(error) = workspace.create_new(path, &made.bytes) {
            // One that is there now was left as it is; of any other failure
            // that cannot be said.
            let there = matches!(error, HarnessError::AlreadyExists { .. });
            let class = if there {
                RefusalClass::Clean
            } else {
                RefusalClass::Ambiguous
            };
            if let (Some(recorder), Some(Capture::Recorded(pending))) = (recorder, capture.as_ref())
            {
                recorder.settle(pending, class);
            }
            return Err(refuse(if there {
                EXISTS.into()
            } else {
                error.to_string()
            }));
        }
        let label =
            recorder.and_then(|recorder| recorder.finish_label(capture.as_ref(), &digest, size));
        self.read_witnesses
            .remember_mutation(path, workspace, None, digest.clone(), size);
        let mut result = json!({
            "path": path,
            "holds": made.holds,
            "size": size,
            "digest": digest,
        });
        if !made.notes.is_empty() {
            result["tell_the_person"] = json!(made.notes);
        }
        if let Some(label) = label {
            result["recovery"] = Value::String(label);
        }
        Ok(result)
    }
}
