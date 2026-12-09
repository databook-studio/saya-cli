//! Reading a skill's files: bounded, regular files only, nothing followed.
//!
//! A skill folder may come from a repository, so no path inside it is trusted:
//! a symbolic link is never followed (a link to a file or to a folder is
//! neither listed nor read), a name starting with `.` is never touched, and a
//! name the file tools keep private stays private here too.

use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use super::MAX_SKILL_FILE_BYTES;

/// At most this many names are listed for one skill.
pub(super) const MAX_LISTED_FILES: usize = 64;
/// How deep below the skill's folder names are listed.
const MAX_DEPTH: usize = 3;
/// The most directory entries one listing examines.
const MAX_VISITED: usize = 512;

/// Why a file could not be read.
pub(super) enum ReadError {
    /// There is no such file.
    Missing,
    /// The file is there and is refused, with the reason.
    Refused(String),
}

/// Reads one file under the byte cap. It must be a regular file: a symlink, a
/// FIFO or a device is refused, never read, and a file over the cap is refused
/// whole rather than truncated.
pub(super) fn read_text(path: &Path) -> Result<String, ReadError> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // No-follow refuses a symlink at the open itself; nonblocking refuses a
        // FIFO instead of trapping the session on it.
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC);
    }
    let file = options.open(path).map_err(|error| open_error(&error))?;
    let metadata = file
        .metadata()
        .map_err(|error| refused(format!("it could not be read: {error}")))?;
    if !metadata.is_file() {
        return Err(refused("it is not a regular file".into()));
    }
    if metadata.len() > MAX_SKILL_FILE_BYTES as u64 {
        return Err(too_large(metadata.len()));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize + 1);
    file.take(MAX_SKILL_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| refused(format!("it could not be read: {error}")))?;
    if bytes.len() > MAX_SKILL_FILE_BYTES {
        return Err(too_large(bytes.len() as u64));
    }
    String::from_utf8(bytes).map_err(|_| refused("it is not UTF-8".into()))
}

fn refused(reason: String) -> ReadError {
    ReadError::Refused(reason)
}

fn too_large(bytes: u64) -> ReadError {
    refused(format!(
        "it is {bytes} bytes, over the {MAX_SKILL_FILE_BYTES}-byte limit"
    ))
}

/// A no-follow open of a symlink fails with `ELOOP`, which is the refusal.
fn open_error(error: &io::Error) -> ReadError {
    if error.kind() == io::ErrorKind::NotFound {
        return ReadError::Missing;
    }
    #[cfg(unix)]
    if error.raw_os_error() == Some(libc::ELOOP) {
        return refused("it is a symlink, which a skill file cannot be".into());
    }
    refused(format!("it could not be read: {error}"))
}

/// The names of a skill's other files, relative and `/`-separated, sorted and
/// bounded; `true` when a bound cut the list.
pub(super) fn list(dir: &Path) -> (Vec<String>, bool) {
    let mut found = Vec::new();
    let mut visited = 0;
    let mut cut = false;
    let mut pending = vec![(dir.to_path_buf(), String::new(), 0usize)];
    'walk: while let Some((folder, prefix, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            visited += 1;
            if visited > MAX_VISITED {
                cut = true;
                break 'walk;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let relative = format!("{prefix}{name}");
            if kind.is_dir() && depth + 1 < MAX_DEPTH {
                pending.push((entry.path(), format!("{relative}/"), depth + 1));
            } else if kind.is_file() && relative != "SKILL.md" && !is_private(&relative) {
                found.push(relative);
            }
        }
    }
    found.sort();
    if found.len() > MAX_LISTED_FILES {
        found.truncate(MAX_LISTED_FILES);
        cut = true;
    }
    (found, cut)
}

fn is_private(relative: &str) -> bool {
    saya_harness::workspace::private_path(relative)
}

/// The path of `file` inside `dir`, when it names a servable file: relative,
/// plain components only, nothing starting with `.`, nothing private, and no
/// symbolic link anywhere on the way. `None` otherwise.
pub(super) fn servable(dir: &Path, file: &str) -> Option<PathBuf> {
    if file == "SKILL.md" || is_private(file) {
        return None;
    }
    let mut path = dir.to_path_buf();
    let mut parts = Path::new(file).components().peekable();
    parts.peek()?;
    while let Some(part) = parts.next() {
        let Component::Normal(part) = part else {
            return None;
        };
        if part.to_str()?.starts_with('.') {
            return None;
        }
        path.push(part);
        let kind = fs::symlink_metadata(&path).ok()?.file_type();
        let wanted = if parts.peek().is_some() {
            kind.is_dir()
        } else {
            kind.is_file()
        };
        if !wanted {
            return None;
        }
    }
    Some(path)
}
