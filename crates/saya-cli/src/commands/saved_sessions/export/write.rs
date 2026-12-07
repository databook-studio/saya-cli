//! Writes the export: never outside the named path, never over an existing
//! file without `--overwrite`, never through a symlink, user-only on unix.

use super::ExportError;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

fn failed(error: std::io::Error) -> ExportError {
    ExportError::Write(error.to_string())
}

pub(crate) fn write_export(path: &Path, bytes: &[u8], overwrite: bool) -> Result<(), ExportError> {
    let existing = fs::symlink_metadata(path).ok();
    if let Some(metadata) = &existing {
        if !metadata.is_file() {
            return Err(ExportError::NotAFile(path.to_path_buf()));
        }
        if !overwrite {
            return Err(ExportError::Exists(path.to_path_buf()));
        }
    }
    if existing.is_none() {
        // `create_new` is the exclusive claim: a file that appears after the
        // check above is refused, not replaced.
        return match options().open(path) {
            Ok(mut file) => file
                .write_all(bytes)
                .and_then(|()| file.sync_all())
                .map_err(failed),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(ExportError::Exists(path.to_path_buf()))
            }
            Err(error) => Err(failed(error)),
        };
    }
    replace(path, bytes)
}

/// Stages beside `path` and renames over it, so a failure leaves the old
/// file byte for byte and the link-free target is replaced as a file.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), ExportError> {
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temp: PathBuf = path.with_file_name(format!(
        ".saya-export.{}.{sequence}.tmp",
        std::process::id()
    ));
    let staged = options()
        .open(&temp)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| fs::rename(&temp, path));
    if let Err(error) = staged {
        let _ = fs::remove_file(&temp);
        return Err(failed(error));
    }
    Ok(())
}
