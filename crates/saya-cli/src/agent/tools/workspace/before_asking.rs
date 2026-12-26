//! What can be told of a write before a person is asked about it.
//!
//! A write the tool would refuse whatever the answer is refused at once, in the
//! words the tool itself uses, so nobody allows an edit that cannot be made. It
//! only ever refuses: the tool checks the file again when it writes.

use saya_agent::ToolError;
use serde_json::Value;

use super::super::DatabaseTools;
use super::dispatch::relative_path;
use super::edit::WORKSPACE_EDIT_MAX_FILE_BYTES;
use super::names::{canonical_name, normalize_arguments};

impl DatabaseTools {
    /// Why this write cannot be made as it stands, or `None`: also for
    /// everything that only the write itself can find out.
    pub(in crate::agent::tools) fn refused_before_asking(
        &self,
        name: &str,
        arguments: &Value,
    ) -> Option<ToolError> {
        let workspace = self.workspace.as_deref()?;
        let name = canonical_name(name);
        let stated = relative_path(workspace, normalize_arguments(name, arguments));
        let (operation, stated) = match name {
            "write" => ("write", self.with_read_witness(&stated, false)),
            "notebook_edit" => ("notebook_edit", self.with_read_witness(&stated, false)),
            "edit" if stated.get("chunk").is_some() => {
                ("append", self.with_read_witness(&stated, true))
            }
            "edit" => ("edit", self.with_read_witness(&stated, true)),
            "create_document" => ("create_document", stated),
            _ => return None,
        };
        super::validate_arguments(name, &stated).ok()?;
        let path = stated.get("path").and_then(Value::as_str)?;
        if name == "create_document" {
            return super::document::refused(workspace, path).err();
        }
        let digest = stated.get("expected_digest");
        // Nothing of a file the tools keep private is told unasked.
        if digest.is_some_and(|digest| !digest.is_null())
            || saya_harness::workspace::private_path(path)
        {
            return None;
        }
        let cap = match name {
            "write" => 0,
            _ => WORKSPACE_EDIT_MAX_FILE_BYTES,
        };
        // An absent file, a folder, a link: the tool's to answer.
        let file = workspace.read(path, cap).ok()?;
        // So are a file too large to edit and one that is not text.
        if name != "write" && (file.size > cap || std::str::from_utf8(&file.bytes).is_err()) {
            return None;
        }
        Some(ToolError::WorkspaceDigestRequired {
            operation,
            path: path.to_owned(),
            size: file.size,
            current_digest: file.digest,
        })
    }
}
