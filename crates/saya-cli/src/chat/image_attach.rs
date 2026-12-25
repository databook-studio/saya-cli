//! What a message carries when it names image files.
//!
//! [`attach`] reads each image the operator's own message names — an `@path`
//! mention, or a path the terminal inserted by drop or paste — through the
//! same bounded read the `read` tool uses:
//!
//! - **size**: [`MAX_IMAGE_BYTES`] per image (the `read` tool's own 3 MiB cap),
//!   refused whole, never shrunk; at most [`MAX_IMAGES`] images per message;
//! - **privacy**: a private path is refused with the `read` tool's sentence;
//! - **signature**: the bytes decide, not the name, as in `read`;
//! - **containment**: a relative path is read through the contained workspace,
//!   so it cannot leave it. An absolute path outside the workspace is read
//!   only because it is in the operator's own typed text — the scan never sees
//!   a file's content, a `!` command's output or a tool result — and under the
//!   same size, privacy and signature rules, through one opened handle.
//!
//! A name that does not exist is plain text and says nothing. Every other
//! refusal is a transcript line, and the path stays in the message as text.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use saya_agent::ImageBlock;
use saya_harness::HarnessError;
use saya_harness::workspace::Workspace;

use super::image_dims::dimensions;
use super::image_paths::candidates;
use crate::agent::tools::workspace::{MAX_IMAGE_BYTES, media_type};

/// The most images one message carries.
pub(crate) const MAX_IMAGES: usize = 4;

/// The images a message carries and the transcript lines that say so.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Attached {
    pub(crate) images: Vec<ImageBlock>,
    pub(crate) lines: Vec<String>,
}

/// How a line about an image that was left out begins.
pub(crate) const LEFT_OUT: &str = "image not attached";

/// The images `message` names, read the way the `read` tool reads them.
pub(crate) fn attach(message: &str, folder: Option<&Path>) -> Attached {
    let mut attached = Attached::default();
    let workspace = folder.and_then(|root| Workspace::open(root).ok());
    for path in candidates(message) {
        let name = display_name(&path);
        if attached.images.len() == MAX_IMAGES {
            attached.lines.push(format!(
                "image not attached: {name} (only {MAX_IMAGES} images ride one message)"
            ));
            continue;
        }
        match load(&path, workspace.as_ref()) {
            Outcome::Missing => {}
            Outcome::Refused(reason) => attached
                .lines
                .push(format!("image not attached: {name} ({reason})")),
            Outcome::Read(bytes, size) => {
                let Some(kind) = media_type(&bytes) else {
                    attached.lines.push(format!(
                        "image not attached: {name} (not a png, jpeg, gif or webp image)"
                    ));
                    continue;
                };
                attached.lines.push(chip(&name, dimensions(&bytes), size));
                attached.images.push(ImageBlock {
                    media_type: kind.to_owned(),
                    data_base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
                });
            }
        }
    }
    attached
}

/// The transcript line for one attached image.
pub(crate) fn chip(name: &str, dims: Option<(u32, u32)>, size: u64) -> String {
    let size = human(size);
    match dims {
        Some((w, h)) => format!("image attached: {name} ({w}×{h}, {size})"),
        None => format!("image attached: {name} ({size})"),
    }
}

fn human(size: u64) -> String {
    match size {
        0..1024 => format!("{size} B"),
        1024..1_048_576 => format!("{:.1} KiB", size as f64 / 1024.0),
        _ => format!("{:.1} MiB", size as f64 / 1_048_576.0),
    }
}

fn display_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

enum Outcome {
    Missing,
    Refused(String),
    Read(Vec<u8>, u64),
}

fn load(path: &str, workspace: Option<&Workspace>) -> Outcome {
    if saya_harness::workspace::private_path(path) {
        return Outcome::Refused(super::mention_attach::private_sentence(path));
    }
    if let Some(workspace) = workspace {
        match workspace.read(path, MAX_IMAGE_BYTES) {
            Ok(file) => return bounded(file.bytes, file.size),
            Err(HarnessError::NotFound { .. }) => return Outcome::Missing,
            Err(HarnessError::PathOutsideRoot { .. }) if Path::new(path).is_absolute() => {}
            Err(error) => return Outcome::Refused(error.to_string()),
        }
    }
    if !Path::new(path).is_absolute() {
        return Outcome::Missing;
    }
    outside(Path::new(path))
}

/// An absolute path outside the workspace the operator typed or dropped.
fn outside(path: &Path) -> Outcome {
    let Ok(real) = path.canonicalize() else {
        return Outcome::Missing;
    };
    if saya_harness::workspace::private_path(&real.to_string_lossy()) {
        return Outcome::Refused(super::mention_attach::private_sentence(
            &path.to_string_lossy(),
        ));
    }
    read_handle(&real)
}

fn read_handle(real: &PathBuf) -> Outcome {
    let Ok(file) = std::fs::File::open(real) else {
        return Outcome::Missing;
    };
    let Ok(meta) = file.metadata() else {
        return Outcome::Missing;
    };
    if !meta.is_file() {
        return Outcome::Refused("not a regular file".to_owned());
    }
    let mut bytes = Vec::new();
    if file
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return Outcome::Missing;
    }
    let size = meta.len().max(bytes.len() as u64);
    bounded(bytes, size)
}

fn bounded(bytes: Vec<u8>, size: u64) -> Outcome {
    if size > MAX_IMAGE_BYTES {
        return Outcome::Refused(format!(
            "{size} bytes is over the {MAX_IMAGE_BYTES}-byte image bound"
        ));
    }
    Outcome::Read(bytes, size)
}

/// The one line refusing a message when the model is known not to take images.
/// `accepts` is the declared-or-catalogue answer; unknown sends and lets the
/// provider answer.
pub(crate) fn model_refusal(model: &str, accepts: Option<bool>) -> Option<String> {
    (accepts == Some(false)).then(|| {
        format!(
            "{model} does not accept images; nothing was sent (set [ai] accepts_images = true if it does)"
        )
    })
}

#[cfg(all(test, unix))]
#[path = "image_attach_tests.rs"]
mod tests;
