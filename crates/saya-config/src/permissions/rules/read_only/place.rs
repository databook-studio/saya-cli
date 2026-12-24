//! Where a command would run, and what only the caller can say about it.
//!
//! This crate states rules and may not start a program, so what `git` itself
//! would read from the repository is asked of the caller ([`ShellPlace::git`]),
//! as is the caller's wider screen for private names.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The place one command line would run in.
#[derive(Clone, Copy)]
pub struct ShellPlace<'a> {
    /// The workspace root. Without one nothing can be vetted.
    pub root: Option<&'a Path>,
    /// The call's own directory, relative to the root.
    pub workdir: Option<&'a str>,
    /// The `PATH` the command would be found on, where the caller knows it.
    pub search_path: Option<&'a OsStr>,
    /// Whether `CDPATH` is set, so a relative `cd` may go elsewhere.
    pub cdpath: bool,
    /// The caller's screen for a name that must not be read, over and above
    /// this crate's own list.
    pub private: &'a dyn Fn(&str) -> bool,
    /// Whether `git` run in the first directory would run no program the
    /// repository (under the second, the root) names.
    pub git: &'a dyn Fn(&Path, &Path) -> bool,
}

impl<'a> ShellPlace<'a> {
    /// A place that knows nothing about the repository: `git` is asked.
    pub fn new(root: Option<&'a Path>) -> Self {
        Self {
            root,
            workdir: None,
            search_path: None,
            cdpath: false,
            private: &|_| false,
            git: &|_, _| false,
        }
    }

    /// Whether a `PATH` entry is read against the current directory, where
    /// the folder's own files would be found as programs.
    pub(super) fn path_is_relative(&self) -> bool {
        self.search_path
            .is_some_and(|path| std::env::split_paths(path).any(|entry| !entry.has_root()))
    }

    /// Whether the `PATH` could find `program` in the folder, as with a `bin`
    /// the folder's own environment put there. Which candidate a shell takes
    /// depends on modes and extensions, so any of them is enough.
    pub(super) fn path_finds_in(&self, root: &Path, program: &str) -> bool {
        let Some(path) = self.search_path else {
            return false;
        };
        std::env::split_paths(path).any(|entry| {
            let held = entry
                .canonicalize()
                .is_ok_and(|entry| entry.starts_with(root));
            candidates(&entry, program).into_iter().any(|file| {
                (held && file.symlink_metadata().is_ok())
                    || file.canonicalize().is_ok_and(|file| file.starts_with(root))
            })
        })
    }
}

/// The files a shell may take for `program` in one `PATH` entry.
fn candidates(entry: &Path, program: &str) -> Vec<PathBuf> {
    let mut files = vec![entry.join(program)];
    if cfg!(windows) {
        let extensions = std::env::var("PATHEXT").unwrap_or_default();
        let standard = ".COM;.EXE;.BAT;.CMD;.VBS;.JS;.WSF;.PS1";
        files.extend(
            extensions
                .split(';')
                .chain(standard.split(';'))
                .filter(|extension| !extension.is_empty())
                .map(|extension| entry.join(format!("{program}{extension}"))),
        );
    }
    files
}
