mod before_asking;
mod definitions;
mod delete;
mod dispatch;
mod document;
mod edit;
mod excerpt;
mod names;
pub(in crate::agent::tools) use edit::MULTI_EDIT_OVERLAP_REFUSAL;
mod glob;
mod grep;
mod grep_types;
mod list;
pub(super) mod notebook;
mod read;
mod validation;
mod witness;
mod write;

pub(super) mod checkpoint;
pub(super) mod redaction_guard;

pub(in crate::agent::tools) use definitions::{
    append_definitions, append_notebook_edit, notebook_edit_last,
};
pub(in crate::agent::tools) use delete::{
    definition as delete_definition, execute as delete_owned,
};
pub(in crate::agent::tools) use dispatch::execute_with_context;
pub(in crate::agent::tools) use document::definition as document_definition;
pub(crate) use document::{NAME as CREATE_DOCUMENT, last as document_last};
pub(in crate::agent::tools) use names::{
    canonical_name, canonicalize_tool_names, is_write_tool, prepare_coding_workspace_tools,
};
// `is_tool_name` is crate-wide: a plugin outside `agent::tools` tells its own
// tools from the core's by it. Argument validation stays where it is used.
pub(crate) use validation::is_tool_name;
pub(in crate::agent::tools) use validation::validate_arguments;

#[cfg(test)]
pub(crate) use edit::WORKSPACE_EDIT_MAX_BYTES;
#[cfg(test)]
pub(crate) use glob::WORKSPACE_GLOB_MAX_MATCHES;
#[cfg(test)]
pub(crate) use grep::{
    WORKSPACE_GREP_MAX_FILE_BYTES, WORKSPACE_GREP_MAX_LINE_BYTES, WORKSPACE_GREP_MAX_MATCHES,
};
#[cfg(test)]
pub(crate) use list::WORKSPACE_LIST_MAX_ENTRIES;
pub(crate) use read::{MAX_IMAGE_BYTES, WORKSPACE_READ_MAX_BYTES, media_type};
#[cfg(test)]
pub(crate) use write::WORKSPACE_WRITE_MAX_BYTES;

pub(in crate::agent::tools) use write::MISSING_FILE_NOT_A_REPLACE;

mod search_lifetime;
mod spool;
pub(in crate::agent::tools) use search_lifetime::{
    WorkspaceTasks, execute_search, validate_search,
};
pub(in crate::agent::tools) use witness::ReadWitnesses;
