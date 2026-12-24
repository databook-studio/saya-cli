//! Where a named path really leads. The path rule reads the text; this follows
//! each component on disk the way the kernel will, so a link cannot carry a
//! vetted command out of the folder or to a private file.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::paths::spellings;
use super::place::ShellPlace;
use crate::sensitive::sensitive_path;

/// Where `name` leads from `from`, which is already resolved. `None` where
/// that cannot be told: a dangling or looping link, an unreadable component.
pub(super) fn follow(from: &Path, name: &str) -> Option<PathBuf> {
    let mut current = from.to_path_buf();
    for component in name.split('/') {
        match component {
            "" | "." => continue,
            ".." => {
                current.pop();
                continue;
            }
            part => current.push(part),
        }
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                current = std::fs::canonicalize(&current).ok()?;
            }
            Ok(_) => {}
            // Nothing is there to open, nor anything a link could be.
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename
                ) => {}
            Err(_) => return None,
        }
    }
    Some(current)
}

/// The directory `name` reaches from `from`, when it is one inside `root`.
pub(super) fn directory(root: &Path, from: &Path, name: &str) -> Option<PathBuf> {
    let reached = follow(from, name)?;
    (reached.starts_with(root) && reached.is_dir()).then_some(reached)
}

/// How one command's arguments are read.
#[derive(Clone, Copy)]
pub(super) struct Reading {
    /// The program walks a directory it is given, following links in it.
    pub(super) no_directories: bool,
    /// `rev:path` names a file in a `git` argument.
    pub(super) revisions: bool,
}

/// Whether every path `arguments` name stays inside `root` and away from
/// private names once resolved from `dir`.
pub(super) fn within(
    place: &ShellPlace<'_>,
    root: &Path,
    dir: &Path,
    arguments: &[String],
    reading: Reading,
) -> bool {
    let allowed = |name: &str| !sensitive_path(name) && !(place.private)(name);
    arguments.iter().all(|argument| {
        let stated = spellings(argument).map(|name| (name, false));
        stated.chain(glued(argument)).all(|(name, guessed)| {
            if name.is_empty() || name == "-" || name == "/dev/null" {
                return true;
            }
            // A value glued to a short option is a guess: read only when it
            // names something.
            if guessed && std::fs::symlink_metadata(dir.join(name)).is_err() {
                return true;
            }
            let Some(reached) = follow(dir, name) else {
                return false;
            };
            let Ok(inside) = reached.strip_prefix(root) else {
                return false;
            };
            let inside = inside.to_string_lossy().replace('\\', "/");
            let revision = reading
                .revisions
                .then(|| name.rsplit_once(':').map(|(_, path)| path))
                .flatten();
            allowed(name)
                && allowed(&inside)
                && revision.is_none_or(allowed)
                && !(reading.no_directories && reached.is_dir())
        })
    })
}

/// The values a cluster of short options may carry: `-flink` names `link`.
fn glued(argument: &str) -> impl Iterator<Item = (&str, bool)> {
    let short = argument.starts_with('-') && !argument.starts_with("--");
    argument
        .char_indices()
        .skip(2)
        .filter(move |_| short)
        .map(|(index, _)| (&argument[index..], true))
}
