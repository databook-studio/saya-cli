//! Why a document was not read, as a sentence a person can act on.

use serde::{Deserialize, Serialize};

use super::kinds;
use super::limits::{MAX_FILE_BYTES, MAX_PAGES};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Refusal {
    #[error(
        "this is not a kind of document that can be read (these are: {})",
        kinds::in_words()
    )]
    OtherKind,
    #[error("this document is larger than {} MiB", MAX_FILE_BYTES / (1024 * 1024))]
    TooLarge,
    #[error(
        "this Office format is not read (.doc, .xls, .ppt, .xlsb): save the document as .docx, \
         .xlsx or .pptx and attach that"
    )]
    OldOffice,
    #[error("this document is password protected")]
    Password,
    #[error("this document is locked in a way that cannot be opened")]
    Locked,
    #[error("this document has more than {MAX_PAGES} pages")]
    TooManyPages,
    #[error("this document holds more text than can be attached")]
    TooMuchText,
    #[error("this document unpacks to far more than can be read")]
    Swells,
    #[error("this document holds pictures, not text")]
    Scanned,
    #[error("there is no text in this document")]
    Empty,
    #[error("too many letters of this document cannot be read")]
    Unreadable,
    #[error("this document is made of more parts than can be read")]
    TooManyParts,
    #[error("this document lists a part twice, so it can be read in more than one way")]
    TwoWays,
    #[error("this document took too long to read")]
    Slow,
    #[error("this document could not be read")]
    Broken,
    #[error("reading this document was stopped")]
    Stopped,
}
