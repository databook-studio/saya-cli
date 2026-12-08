//! The one rule for version-control metadata: the file tools and the
//! composer's `@` list never walk into these directories.

/// The directory names of the version-control systems the tools skip.
const VCS_DIRECTORIES: [&str; 4] = [".git", ".hg", ".svn", ".jj"];

/// Whether any component of `path` (workspace-relative, `/`-separated) names
/// version-control metadata: a directory, or the `.git` file a worktree or
/// submodule keeps. Case-insensitive, so a case-folding filesystem cannot
/// reach `.GIT` past it.
pub fn vcs_metadata_path(path: &str) -> bool {
    path.split('/').any(|part| {
        VCS_DIRECTORIES
            .iter()
            .any(|name| part.eq_ignore_ascii_case(name))
    })
}

#[cfg(test)]
mod tests {
    use super::vcs_metadata_path;

    #[test]
    fn names_metadata_at_any_depth_and_nothing_else() {
        for path in [
            ".git",
            ".git/config",
            "a/.hg/x",
            "a/b/.SVN",
            "x/.jj/y",
            ".GIT/HEAD",
        ] {
            assert!(vcs_metadata_path(path), "{path}");
        }
        for path in [
            "",
            "src/lib.rs",
            ".github/ci.yml",
            "a.git",
            "gitx/.gitignore",
            ".jjx",
        ] {
            assert!(!vcs_metadata_path(path), "{path}");
        }
    }
}
