//! Reading the file, and changing it under a lock: re-read, write a private
//! temporary file beside it and rename it over. A link is refused, and a file
//! that cannot be read is never written over.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::document::Document;
use super::{MAX_MEMORY_FILE_BYTES, MemoryError};

/// How long a change waits for another process to finish its own. A change
/// takes milliseconds, and a person is waiting on this one.
const LOCK_WAIT: Duration = Duration::from_secs(1);

/// The file's text; empty when there is no file.
pub(super) fn read(path: &Path) -> Result<String, MemoryError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(_) => return Err(MemoryError::Unreadable),
    };
    if !metadata.is_file() || metadata.len() > MAX_MEMORY_FILE_BYTES {
        return Err(MemoryError::Unreadable);
    }
    let mut text = String::new();
    File::open(path)
        .and_then(|file| {
            file.take(MAX_MEMORY_FILE_BYTES + 1)
                .read_to_string(&mut text)
        })
        .map_err(|_| MemoryError::Unreadable)?;
    if text.len() as u64 > MAX_MEMORY_FILE_BYTES {
        return Err(MemoryError::Unreadable);
    }
    Ok(text)
}

/// Applies `change` to the file as it is now, and writes it only when the
/// change altered it.
pub(super) fn change<T>(
    path: &Path,
    change: impl FnOnce(&mut Document) -> Result<T, MemoryError>,
) -> Result<T, MemoryError> {
    let _held = lock(path)?;
    let before = read(path)?;
    let mut document = Document::parse(&before);
    let outcome = change(&mut document)?;
    let after = document.render();
    if after != before {
        if after.len() as u64 > MAX_MEMORY_FILE_BYTES {
            return Err(MemoryError::TooMuchText);
        }
        replace(path, &after)?;
    }
    Ok(outcome)
}

#[cfg(unix)]
fn private() -> OpenOptions {
    let mut options = OpenOptions::new();
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

#[cfg(not(unix))]
fn private() -> OpenOptions {
    OpenOptions::new()
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// The lock beside the file, released when the handle drops.
fn lock(path: &Path) -> Result<File, MemoryError> {
    let failed = |_| MemoryError::Unwritable;
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    let lock = beside(path, ".lock");
    if fs::symlink_metadata(&lock).is_ok_and(|found| !found.is_file()) {
        return Err(MemoryError::Unwritable);
    }
    let file = private()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock)
        .map_err(failed)?;
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if started.elapsed() < LOCK_WAIT => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return Err(MemoryError::Unwritable),
        }
    }
}

fn replace(path: &Path, text: &str) -> Result<(), MemoryError> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let temporary = beside(path, &format!(".{}-{n}.tmp", std::process::id()));
    let written = private()
        .create_new(true)
        .write(true)
        .open(&temporary)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        fs::remove_file(&temporary).ok();
    }
    written.map_err(|_| MemoryError::Unwritable)
}
