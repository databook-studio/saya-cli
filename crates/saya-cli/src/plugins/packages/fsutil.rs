//! Small file helpers the lock and the trust file share.

use std::fs;
use std::io::Write;
use std::path::Path;

use super::fetch::unique;

/// Replaces `path` with `bytes` in one step: a temporary file beside it, then a
/// rename, so a reader sees the old file or the new one and never half of
/// either. A symbolic link at `path` is refused, not followed.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let io = |error: std::io::Error| error.kind().to_string();
    let parent = path.parent().ok_or("no parent folder")?;
    fs::create_dir_all(parent).map_err(io)?;
    if fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err("the file is a symbolic link".into());
    }
    let temporary = parent.join(format!(".tmp-{}", unique()));
    let written = fs::File::create_new(&temporary)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| fs::rename(&temporary, path));
    if let Err(error) = written {
        let _ = fs::remove_file(&temporary);
        return Err(io(error));
    }
    Ok(())
}
