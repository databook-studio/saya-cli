//! What a page is in each kind of document. A PDF has pages. The others do not
//! say in the file where their pages end, so they are given in other pieces,
//! and called by another word.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Unit {
    #[default]
    Page,
    /// A slide of a presentation, hidden ones counted.
    Slide,
    /// About a page's worth of a text.
    Stretch,
    /// Some rows of one sheet.
    Rows,
}

impl Unit {
    /// The word for one of them.
    pub(crate) fn one(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Slide => "slide",
            Self::Stretch | Self::Rows => "part",
        }
    }

    /// The word for `count` of them.
    pub(crate) fn many(self, count: usize) -> &'static str {
        match (self, count) {
            (_, 1) => self.one(),
            (Self::Page, _) => "pages",
            (Self::Slide, _) => "slides",
            (Self::Stretch | Self::Rows, _) => "parts",
        }
    }

    /// What the word means, where it does not say so itself.
    pub(crate) fn meaning(self) -> Option<&'static str> {
        match self {
            Self::Page | Self::Slide => None,
            Self::Stretch => {
                Some("a part is about a page of text: the file does not say where its pages end")
            }
            Self::Rows => Some("a part is some rows of one sheet, named in its first line"),
        }
    }
}
