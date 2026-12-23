//! The user's own `instructions.md`, read and replaced whole: the one
//! instructions file an application writes. A project file is never written.
//!
//! The file is a regular file or it is refused, a symbolic link included; a
//! write is staged beside it, private to its owner, and renamed into place.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use saya_config::personal_instructions_path;
use sha2::{Digest, Sha256};

/// The largest file read at all: past it, a text editor is the tool.
const MAX_READ_BYTES: u64 = 64 * 1024;

/// The file's text (empty when there is none) and the digest of its bytes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Current {
    pub(crate) text: String,
    pub(crate) digest: String,
}

/// The current file under `config_dir`, or why it is not served.
pub(crate) fn read(config_dir: &Path) -> Result<Current, String> {
    let path = personal_instructions_path(config_dir);
    let mut bytes = Vec::new();
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(failed("read", &error)),
        Ok(meta) if !meta.is_file() => {
            return Err("instructions.md is not a regular file (a link is refused)".into());
        }
        Ok(_) => {
            let mut options = OpenOptions::new();
            options.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC);
            }
            let file = options
                .open(&path)
                .map_err(|error| failed("read", &error))?;
            file.take(MAX_READ_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| failed("read", &error))?;
        }
    }
    if bytes.len() as u64 > MAX_READ_BYTES {
        return Err(format!("instructions.md is over {MAX_READ_BYTES} bytes"));
    }
    let digest = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let text = String::from_utf8(bytes).map_err(|_| "instructions.md is not UTF-8".to_owned())?;
    Ok(Current { text, digest })
}

/// Replaces the file with `text`, or removes it when `text` is empty, if it
/// still has `expected_digest`.
pub(crate) fn write(
    config_dir: &Path,
    text: &str,
    expected_digest: &str,
    max_bytes: usize,
) -> Result<Current, String> {
    if text.len() > max_bytes {
        return Err(format!("the instructions are over {max_bytes} bytes"));
    }
    if saya_types::redact(text) != text {
        return Err("the text looks like it holds a secret (a key, token or password)".into());
    }
    if read(config_dir)?.digest != expected_digest {
        return Err("instructions.md changed since it was read: get it again".into());
    }
    let path = personal_instructions_path(config_dir);
    if text.is_empty() {
        match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(failed("removed", &error));
            }
            _ => return read(config_dir),
        }
    }
    fs::create_dir_all(config_dir).map_err(|error| failed("written", &error))?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let staged = config_dir.join(format!(
        ".instructions.md.{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let written = stage(&staged, text).and_then(|()| fs::rename(&staged, &path));
    if let Err(error) = written {
        let _ = fs::remove_file(&staged);
        return Err(failed("written", &error));
    }
    read(config_dir)
}

fn stage(path: &Path, text: &str) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

fn failed(what: &str, error: &io::Error) -> String {
    format!("instructions.md could not be {what}: {}", error.kind())
}
