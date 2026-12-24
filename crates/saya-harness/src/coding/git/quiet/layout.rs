//! What the files on disk say about where a repository keeps itself.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The hook a read can run. Git for Windows also takes an `.exe`.
pub(super) fn has_read_hook(hooks: &Path) -> bool {
    ["post-index-change", "post-index-change.exe"]
        .iter()
        .any(|name| std::fs::symlink_metadata(hooks.join(name)).is_ok())
}

/// Whether `top` is a linked worktree of the repository at `common`: its own
/// data names it back, which only that repository's owner can have written.
pub(super) fn linked_worktree(top: &Path, git_dir: &Path, common: &Path) -> bool {
    git_dir.parent() == Some(common.join("worktrees").as_path())
        && std::fs::read_to_string(git_dir.join("gitdir")).is_ok_and(|named| {
            same(
                &git_dir.join(named.trim_end_matches([' ', '\t', '\n', '\r'])),
                &top.join(".git"),
            )
        })
}

/// Whether `top/.git` is a file naming `git_dir`, as a submodule's is.
pub(super) fn points_back(top: &Path, git_dir: &Path) -> bool {
    std::fs::read_to_string(top.join(".git")).is_ok_and(|text| {
        text.strip_prefix("gitdir: ")
            .is_some_and(|named| same(&top.join(named.trim_end_matches(['\r', '\n'])), git_dir))
    })
}

/// The submodule at `path`, when it is checked out and `git` would go into it.
/// `None` when that cannot be told, or the path goes through a link.
pub(super) fn entered(path: &Path) -> Option<Option<PathBuf>> {
    match std::fs::symlink_metadata(path.join(".git")) {
        Ok(_) => path
            .canonicalize()
            .ok()
            .filter(|real| real == path)
            .map(Some),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Some(None)
        }
        Err(_) => None,
    }
}

fn same(left: &Path, right: &Path) -> bool {
    matches!(
        (left.canonicalize(), right.canonicalize()),
        (Ok(left), Ok(right)) if left == right
    )
}
