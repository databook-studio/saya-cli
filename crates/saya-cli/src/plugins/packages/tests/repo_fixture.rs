//! A throwaway Git repository for the fetch tests, built with the system `git`
//! in an environment that reads no user configuration.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) struct Repo {
    pub(crate) dir: tempfile::TempDir,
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
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().expect("a repo folder");
        git(dir.path(), &["init", "--quiet", "--initial-branch=main"]);
        Self { dir }
    }

    pub(crate) fn path(&self) -> &Path {
        self.dir.path()
    }

    pub(crate) fn url(&self) -> String {
        format!("file://{}", self.path().display())
    }

    pub(crate) fn write(&self, path: &str, text: &str) -> &Self {
        let full = self.path().join(path);
        fs::create_dir_all(full.parent().expect("a parent")).expect("folders");
        fs::write(full, text).expect("a file");
        self
    }

    pub(crate) fn commit(&self) -> String {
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
    /// A repository whose one commit holds a tree DAG: `depth` levels of
    /// `width` entries, every entry of a level pointing at the same child tree.
    /// The pack is a few kilobytes; listing it recursively names
    /// `width^depth` paths.
    pub(crate) fn dag(&self, width: usize, depth: usize) -> &Self {
        let blob = git_in(self.path(), &["hash-object", "-w", "--stdin"], "x\n");
        let mut tree = git_in(
            self.path(),
            &["mktree"],
            &format!("100644 blob {blob}\tleaf.md\n"),
        );
        for _ in 0..depth {
            let rows: String = (0..width)
                .map(|n| format!("040000 tree {tree}\td{n:04}\n"))
                .collect();
            tree = git_in(self.path(), &["mktree"], &rows);
        }
        let commit = git_in(
            self.path(),
            &[
                "-c",
                "commit.gpgsign=false",
                "commit-tree",
                &tree,
                "-m",
                "dag",
            ],
            "",
        );
        git(self.path(), &["update-ref", "refs/heads/main", &commit]);
        self
    }

    pub(crate) fn good(&self) -> &Self {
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

/// Runs git with `input` on stdin and returns its trimmed stdout.
pub(super) fn git_in(dir: &Path, args: &[&str], input: &str) -> String {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new("git")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("git runs");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input.as_bytes())
        .expect("input written");
    let output = child.wait_with_output().expect("git finishes");
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}
