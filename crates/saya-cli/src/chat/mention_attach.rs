//! What a message carries when it names files: `@path` mentions, read the way
//! the `read` tool reads them.
//!
//! [`attach`] opens the run's contained workspace and reads each named path
//! through the same bounded read: [`MAX_FILE_BYTES`] per file,
//! [`MAX_TOTAL_BYTES`] for all of them, at most [`MAX_MENTIONS`] files. A file
//! over the per-file bound is named with its size, never truncated into the
//! message. A path the file tools refuse is refused with the read tool's own
//! sentence. A message that mentions nothing is returned untouched, and a run
//! with no workspace attaches nothing.

use saya_harness::workspace::Workspace;

use super::document_attach::{self, Taken};
use crate::documents::kinds::is_document_name;

/// The most files one message carries, however many it mentions.
pub(crate) const MAX_MENTIONS: usize = 8;

/// The most bytes one mentioned file contributes to the message.
pub(crate) const MAX_FILE_BYTES: u64 = 16 * 1024;

/// The most bytes every mentioned file contributes together.
pub(crate) const MAX_TOTAL_BYTES: usize = 64 * 1024;

/// The line that introduces what a message carries.
pub(crate) const HEADER: &str = "--- mentioned files ---";

/// The `@path` tokens `message` names, in the order they appear, without the
/// `@` and without repeats, bounded to [`MAX_MENTIONS`].
pub(crate) fn mentioned(message: &str) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for token in message.split_whitespace() {
        let Some(path) = token.strip_prefix('@') else {
            continue;
        };
        let path = path.trim_end_matches([',', ';', ':', '.', ')', ']', '}', '?', '!']);
        if path.is_empty() || paths.iter().any(|seen| seen == path) {
            continue;
        }
        if paths.len() == MAX_MENTIONS {
            break;
        }
        paths.push(path.to_owned());
    }
    paths
}

/// `message` as the run receives it: the operator's words, then every file the
/// message mentions, read through the run's own contained workspace.
///
/// A message that mentions nothing is returned untouched — the request is
/// exactly the words that were typed — and so is one whose run has no
/// workspace: there is no file a run without one is allowed to read.
pub(crate) fn attach(message: &str, workspace: Option<&Workspace>) -> String {
    attach_noting(message, workspace, &[], &mut Vec::new()).0
}

/// [`attach`], adding a line to `left_out` for each file that was not carried,
/// with the bytes the files took. `documents` are the ones the message names,
/// read before (`document_attach`): each leaves one line here, and its text
/// goes ahead of the message.
pub(crate) fn attach_noting(
    message: &str,
    workspace: Option<&Workspace>,
    documents: &[Taken],
    left_out: &mut Vec<String>,
) -> (String, usize) {
    // An image is attached as an image (`image_attach`), never inlined as text.
    let mut paths = mentioned(message);
    paths.retain(|path| !super::image_paths::is_image_name(path));
    if paths.is_empty() {
        return (message.to_owned(), 0);
    }
    let mut carried = format!("{message}\n\n{HEADER}\n");
    // The documents are sure of some of the room.
    let reserved = document_attach::reserved(documents.len());
    let mut spent = reserved;
    for path in paths {
        if let Some(document) = documents.iter().find(|taken| taken.name == path) {
            match &document.read {
                Ok(read) => carried.push_str(&document_attach::line(&path, read)),
                Err(why) => {
                    carried.push_str(&block(&path, &format!("not attached: {why}")));
                    left_out.push(format!("not attached: {path} ({why})"));
                }
            }
            continue;
        }
        // Its bytes are no text: a surface that did not read it says so.
        if is_document_name(&path) && workspace.is_some() {
            carried.push_str(&block(&path, "not attached: documents are not read here"));
            left_out.push(format!(
                "not attached: {path} (documents are not read here)"
            ));
            continue;
        }
        let before = spent;
        let block = entry(&path, workspace, &mut spent);
        // A block with no body is a header that states why.
        if spent == before && block.lines().count() == 1 {
            let why = block.trim().trim_matches('-').trim();
            left_out.push(format!("not attached: {why}"));
        }
        carried.push_str(&block);
    }
    (carried, spent - reserved)
}

/// One mentioned file's block: its bytes, its size, or the refusal that kept
/// it out.
fn entry(path: &str, workspace: Option<&Workspace>, spent: &mut usize) -> String {
    let Some(workspace) = workspace else {
        return block(path, &format!("not attached: {}", NO_WORKSPACE));
    };
    if let Err(refusal) = admit(path) {
        return block(path, &format!("refused: {refusal}"));
    }
    let file = match workspace.read(path, MAX_FILE_BYTES) {
        Ok(file) => file,
        Err(error) => return block(path, &format!("refused: {}", error)),
    };
    if file.size > MAX_FILE_BYTES {
        return block(
            path,
            &format!(
                "not attached: {} bytes is over the {MAX_FILE_BYTES}-byte mention bound",
                file.size
            ),
        );
    }
    if *spent + file.bytes.len() > MAX_TOTAL_BYTES {
        return block(
            path,
            &format!("not attached: the {MAX_TOTAL_BYTES}-byte mention total is spent"),
        );
    }
    *spent += file.bytes.len();
    format!(
        "--- {path} ({} bytes) ---\n{}\n",
        file.size,
        String::from_utf8_lossy(&file.bytes)
    )
}

/// What a run with no workspace says about a mention: the read tool's own
/// refusal, so the model reads one sentence for one absence.
const NO_WORKSPACE: &str = "no workspace is available in this run";

/// One refused or unread block, in the header's own shape.
fn block(path: &str, reason: &str) -> String {
    format!("--- {path} ({reason}) ---\n")
}

/// The read tool's refusal for `path`, or `Ok` when it will read it: the one
/// privacy rule, stated in the read tool's own words.
fn admit(path: &str) -> Result<(), String> {
    if saya_harness::workspace::private_path(path) {
        return Err(private_sentence(path));
    }
    Ok(())
}

/// The sentence the read tool answers a private path with.
pub(crate) fn private_sentence(path: &str) -> String {
    saya_agent::ToolError::WorkspacePrivatePath {
        path: path.to_owned(),
    }
    .to_string()
}

#[cfg(all(test, unix))]
#[path = "mention_attach_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mention_read_tests.rs"]
mod read_tests;
