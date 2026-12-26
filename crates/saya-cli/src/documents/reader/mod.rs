//! The text of a document, page by page. Runs inside the reader process: every
//! input here is a stranger's file, so every loop has a bound.

use super::limits::MAX_FILE_BYTES;
use super::{Document, Refusal};

mod layout;
pub(crate) mod office;
pub(crate) mod pdf;

/// Reads one document. What kind it is is told by its bytes, never by a name.
pub(crate) fn read(bytes: Vec<u8>) -> Result<Document, Refusal> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Refusal::TooLarge);
    }
    // Told by its first bytes, where a PDF may start a little later.
    if office::is_one(&bytes) {
        return office::read(&bytes);
    }
    if pdf::is_one(&bytes) {
        return pdf::read(bytes);
    }
    Err(Refusal::OtherKind)
}
