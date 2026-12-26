//! What one attached document, and one chat, may cost.

const MIB: usize = 1024 * 1024;

/// The largest file read.
pub(crate) const MAX_FILE_BYTES: usize = 10 * MIB;
/// The most pages of one document.
pub(crate) const MAX_PAGES: usize = 300;
/// The most text taken from one document.
pub(crate) const MAX_TEXT_BYTES: usize = 2 * MIB;
/// The most documents one message carries.
pub(crate) const MAX_DOCUMENTS: usize = 4;
/// The most documents one chat holds: the oldest makes room.
pub(crate) const MAX_HELD: usize = 8;
/// The most bytes one compressed part may open to.
pub(crate) const MAX_STREAM_BYTES: usize = 16 * MIB;
/// The most bytes all compressed parts may open to, pictures apart.
pub(crate) const MAX_OPENED_BYTES: usize = 256 * MIB;
/// The most bytes of pictures opened to look at their size.
pub(crate) const MAX_OPENED_PICTURES: usize = 256 * MIB;
/// The most drawing commands of all pages together.
pub(crate) const MAX_CONTENT_BYTES: usize = 64 * MIB;
/// The most letters placed on one page.
pub(crate) const MAX_GLYPHS: usize = 1_000_000;
/// The most parts an Office file is made of.
pub(crate) const MAX_PARTS: usize = 20_000;
/// The largest macro part whose modules are named.
pub(crate) const MAX_MACRO_BYTES: usize = 16 * MIB;
/// The most losses one document reports.
pub(crate) const MAX_NOTES: usize = 2_000;
/// How long the reader process may run.
pub(crate) const READ_SECONDS: u64 = 10;
/// The most memory the reader process may hold.
pub(crate) const MAX_MEMORY_BYTES: u64 = 512 * MIB as u64;
/// The most bytes taken from the reader's answer. JSON escapes a line break
/// as two bytes, so the answer may be larger than the text it carries.
pub(crate) const MAX_ANSWER_BYTES: usize = 2 * MAX_TEXT_BYTES + 256 * 1024;
