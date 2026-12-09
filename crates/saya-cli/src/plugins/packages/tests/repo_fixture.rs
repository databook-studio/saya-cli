//! A throwaway Git repository for the fetch tests, built with the system `git`
//! in an environment that reads no user configuration.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) struct Repo {
    pub(super) dir: tempfile::TempDir,
}

pub(super) fn git(dir: &Path, args: &[&str]) -> String {
    git_with(dir, &[], args)
}

pub(super) fn git_with(dir: &Path, config: &[String], args: &[&str]) -> String {
    let mut command = Command::new("git");
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .current_dir(dir);
    for pair in config {
        command.arg("-c").arg(pair);
    }
    let output = command.args(args).output().expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

impl Repo {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().expect("a repo folder");
        git(dir.path(), &["init", "--quiet", "--initial-branch=main"]);
        Self { dir }
    }

    pub(super) fn path(&self) -> &Path {
        self.dir.path()
    }

    pub(super) fn url(&self) -> String {
        format!("file://{}", self.path().display())
    }

    pub(super) fn write(&self, path: &str, text: &str) -> &Self {
        let full = self.path().join(path);
        fs::create_dir_all(full.parent().expect("a parent")).expect("folders");
        fs::write(full, text).expect("a file");
        self
    }

    pub(super) fn commit(&self) -> String {
        git(self.path(), &["add", "-A", "--force"]);
        git(
            self.path(),
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "-m",
                "c",
                "--allow-empty",
            ],
        );
        git(self.path(), &["rev-parse", "HEAD"])
    }

    /// A package that passes validation.
    pub(super) fn good(&self) -> &Self {
        self.write("package.toml", super::fixtures::MANIFEST)
            .write("commands/review.md", super::fixtures::COMMAND)
            .write("skills/review/SKILL.md", super::fixtures::SKILL)
    }
}

pub(super) fn scratch_entries(work: &Path) -> Vec<PathBuf> {
    fs::read_dir(work)
        .map(|entries| entries.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default()
}
