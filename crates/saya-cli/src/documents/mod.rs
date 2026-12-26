//! Attached documents: a document is turned into text by a process of its own,
//! and held for the chat it was attached to.

use serde::{Deserialize, Serialize};

pub(crate) mod child;
mod confine;
mod decimal;
pub(crate) mod kinds;
pub(crate) mod limits;
pub(crate) mod note;
mod parent;
pub(crate) mod reader;
mod refusal;
pub(crate) mod shelf;
pub(crate) mod show;
mod unit;
mod watch;
pub(crate) mod writer;

pub(crate) use note::{Loss, Note, column_name};
pub(crate) use parent::{Stop, read};
pub(crate) use refusal::Refusal;
pub(crate) use unit::Unit;

/// The text of one document, and what of it could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Document {
    /// What one of its pages is.
    #[serde(default)]
    pub unit: Unit,
    /// The text of each page.
    pub pages: Vec<String>,
    pub notes: Vec<Note>,
}
