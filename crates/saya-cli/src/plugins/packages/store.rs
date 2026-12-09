//! The content-addressed store: `<state>/packages/<digest>/` holds one package's
//! files, written by Saya itself with plain permissions. Every load re-reads the
//! folder and compares its digest, so a file changed on disk since install is
//! refused rather than loaded.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::fetch::unique;
use super::limits::{MAX_DEPTH, MAX_FILES, MAX_TOTAL_BYTES};
use super::tree::{File, Kind, Package, digest};
use crate::plugins::skills::read_capped;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum StoreError {
    #[error("the package is not in the store")]
    Missing,
    #[error("the stored package no longer matches its digest ({0})")]
    Tampered(String),
    #[error("the store could not be used: {0}")]
    Io(String),
}

/// How old a staging folder must be before the next install removes it.
const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(3600);

pub(crate) struct Store {
    root: PathBuf,
}

/// A package digest: 64 lowercase hex digits, and so never a path.
pub(crate) fn is_digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn io(error: std::io::Error) -> StoreError {
    StoreError::Io(error.kind().to_string())
}

impl Store {
    pub(crate) fn new(state_dir: &Path) -> Self {
        Self {
            root: state_dir.join("packages"),
        }
    }

    pub(crate) fn dir(&self, digest: &str) -> PathBuf {
        self.root.join(digest)
    }

    fn checked(&self, text: &str) -> Result<PathBuf, StoreError> {
        is_digest(text)
            .then(|| self.dir(text))
            .ok_or_else(|| StoreError::Io("that is not a package digest".into()))
    }

    /// Writes the package under its digest. A copy already there that still
    /// verifies is kept; one that does not is replaced.
    pub(crate) fn install(&self, package: &Package) -> Result<PathBuf, StoreError> {
        let target = self.checked(&package.digest)?;
        if self.verify(&package.digest).is_ok() {
            return Ok(target);
        }
        fs::create_dir_all(&self.root).map_err(io)?;
        self.sweep_stale();
        let staging = self.root.join(format!(".tmp-{}", unique()));
        if let Err(error) = write_files(&staging, &package.files) {
            let _ = fs::remove_dir_all(&staging);
            return Err(error);
        }
        let _ = self.remove(&package.digest);
        if let Err(error) = fs::rename(&staging, &target) {
            let _ = fs::remove_dir_all(&staging);
            // A concurrent install of the same package is as good as ours.
            return self.verify(&package.digest).or(Err(io(error)));
        }
        Ok(target)
    }

    /// Removes staging folders an interrupted install left behind. Only
    /// `.tmp-*` folders older than [`STALE_AFTER`] are touched, so a running
    /// install's staging area is left alone.
    fn sweep_stale(&self) {
        let Ok(entries) = fs::read_dir(&self.root) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let named = entry.file_name().to_string_lossy().starts_with(".tmp-");
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > STALE_AFTER);
            if named && old && entry.path().is_dir() {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }

    /// Re-reads the installed package and checks it still hashes to `digest`.
    pub(crate) fn verify(&self, digest_text: &str) -> Result<PathBuf, StoreError> {
        self.read(digest_text).map(|(dir, _)| dir)
    }

    /// The verified folder and the files it holds.
    pub(crate) fn read(&self, digest_text: &str) -> Result<(PathBuf, Vec<File>), StoreError> {
        let dir = self.checked(digest_text)?;
        match fs::symlink_metadata(&dir) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(StoreError::Missing);
            }
            Err(error) => return Err(io(error)),
            Ok(meta) if !meta.is_dir() => {
                return Err(StoreError::Tampered(
                    "the package folder is not a folder".into(),
                ));
            }
            Ok(_) => {}
        }
        let mut files = Vec::new();
        let mut total = 0u64;
        read_folder(&dir, "", 1, &mut files, &mut total)?;
        if digest(&files) != digest_text {
            return Err(StoreError::Tampered("its contents differ".into()));
        }
        Ok((dir, files))
    }

    pub(crate) fn remove(&self, digest_text: &str) -> Result<(), StoreError> {
        let dir = self.checked(digest_text)?;
        match fs::symlink_metadata(&dir) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(io(error)),
            Ok(meta) if meta.file_type().is_symlink() => fs::remove_file(&dir).map_err(io),
            Ok(_) => fs::remove_dir_all(&dir).map_err(io),
        }
    }
}

fn write_files(staging: &Path, files: &[File]) -> Result<(), StoreError> {
    for file in files {
        let path = staging.join(&file.path);
        fs::create_dir_all(path.parent().unwrap_or(staging)).map_err(io)?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o644);
        }
        options
            .open(&path)
            .and_then(|mut out| out.write_all(&file.bytes))
            .map_err(io)?;
    }
    Ok(())
}

fn tampered(path: &str, why: &str) -> StoreError {
    StoreError::Tampered(format!("{path}: {why}"))
}

fn read_folder(
    dir: &Path,
    prefix: &str,
    depth: usize,
    files: &mut Vec<File>,
    total: &mut u64,
) -> Result<(), StoreError> {
    if depth > MAX_DEPTH {
        return Err(tampered(prefix, "too deep"));
    }
    for entry in fs::read_dir(dir).map_err(io)? {
        let entry = entry.map_err(io)?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| tampered(prefix, "a name is not UTF-8"))?;
        let relative = format!("{prefix}{name}");
        let meta = fs::symlink_metadata(entry.path()).map_err(io)?;
        if meta.is_dir() {
            read_folder(
                &entry.path(),
                &format!("{relative}/"),
                depth + 1,
                files,
                total,
            )?;
            continue;
        }
        if !meta.is_file() {
            return Err(tampered(&relative, "not a regular file"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o111 != 0 {
                return Err(tampered(&relative, "it is executable"));
            }
        }
        *total = total.saturating_add(meta.len());
        if files.len() >= MAX_FILES || *total > MAX_TOTAL_BYTES {
            return Err(tampered(&relative, "over the package limits"));
        }
        let text = read_capped(&entry.path())
            .map_err(|reason| tampered(&relative, &reason))?
            .ok_or_else(|| tampered(&relative, "it vanished"))?;
        files.push(File {
            path: relative,
            kind: Kind::File,
            bytes: text.into_bytes(),
        });
    }
    Ok(())
}
