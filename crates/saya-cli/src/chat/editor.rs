//! The editor a front can ask to insert text: the host's own buffer, cell or
//! notebook, on a surface that has one (`saya acp`, when the client advertised
//! the capability).
//!
//! It is a port, not an effect: asking runs nothing and writes no workspace
//! file, and the host decides whether to apply the text. A front without an
//! editor returns none, and the run then carries no tool for it.

use async_trait::async_trait;

/// Where the host should put the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// At the cursor of the active editor.
    Cursor,
    /// In a new cell (a notebook host) or a new buffer.
    NewCell,
}

impl Target {
    /// The names a host and a model use for the targets, in wire spelling.
    pub(crate) const NAMES: [&'static str; 2] = ["cursor", "newCell"];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Cursor => Self::NAMES[0],
            Self::NewCell => Self::NAMES[1],
        }
    }

    pub(crate) fn parse(name: &str) -> Option<Self> {
        [Self::Cursor, Self::NewCell]
            .into_iter()
            .find(|target| target.name() == name)
    }
}

/// One request to insert text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Insertion {
    pub(crate) text: String,
    /// A language hint for the host's highlighting, e.g. `sql`.
    pub(crate) language: Option<String>,
    pub(crate) target: Target,
}

#[async_trait]
pub(crate) trait EditorHost: Send + Sync {
    /// Asks the editor to insert the text. `Ok(true)` when it applied it,
    /// `Ok(false)` when it declined (the host's decision, not a fault), and an
    /// error sentence when the host could not answer.
    async fn insert(&self, insertion: Insertion) -> Result<bool, String>;
}
