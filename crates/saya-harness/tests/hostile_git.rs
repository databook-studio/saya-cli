//! The engine's own git reads in a folder that names programs: the start
//! snapshot, the shell changes, and their diff run none of them.
#![cfg(unix)]

use std::{collections::HashSet, fs, os::unix::fs::PermissionsExt, path::Path, time::Duration};

use saya_agent::CancellationToken;
use saya_harness::coding::{
    git::GitService,
    local::shell_changes::{capture_start, shell_changes, shell_diff},
};

use support::{TempRoot, git_args, git_executable, repository, run_git, state_root};

#[path = "snapshot_symlinks/support.rs"]
mod support;

const DEADLINE: Duration = Duration::from_secs(10);

/// A script that leaves `ran` behind when anything runs it.
fn program(temp: &TempRoot) -> (String, std::path::PathBuf) {
    let marker = temp.path().join("ran");
    let path = temp.path().join("program.sh");
    fs::write(
        &path,
        format!("#!/bin/sh\necho ran >> '{}'\ncat\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    (path.display().to_string(), marker)
}

/// Snapshot, change, then review and diff.
async fn review(temp: &TempRoot, root: &Path, change: impl Fn()) {
    let service = GitService::new(git_executable(), state_root(temp.path())).unwrap();
    let token = CancellationToken::new();
    let start = capture_start(&service, root, &token, DEADLINE).await;
    change();
    let changes = shell_changes(&service, root, &start, &HashSet::new(), &token).await;
    let _ = shell_diff(&service, root, &start, &changes, &token).await;
}

#[tokio::test]
async fn a_worktree_setting_runs_nothing() {
    let temp = TempRoot::new("hostile-worktree");
    let git = git_executable();
    let root = repository(temp.path(), &git);
    let (program, marker) = program(&temp);
    fs::write(root.join(".gitattributes"), "*.txt filter=x\n").unwrap();
    for args in [
        &["config", "extensions.worktreeConfig", "true"][..],
        &["config", "--worktree", "filter.x.clean", &program],
    ] {
        run_git(&git, temp.path(), git_args(&root, args));
    }
    review(&temp, &root, || {
        fs::write(root.join("tracked.txt"), "changed\n").unwrap();
    })
    .await;
    assert!(!marker.exists(), "a repository program ran");
}

#[tokio::test]
async fn a_submodules_own_settings_run_nothing() {
    let temp = TempRoot::new("hostile-submodule");
    let git = git_executable();
    let root = repository(temp.path(), &git);
    let inner = root.join("inner");
    fs::create_dir(&inner).unwrap();
    let identity = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
    let commit = |dir: &Path, args: &[&str]| {
        let mut all = identity.to_vec();
        all.extend_from_slice(args);
        run_git(&git, temp.path(), git_args(dir, &all));
    };
    commit(&inner, &["init", "-q"]);
    fs::write(inner.join("a.txt"), "a\n").unwrap();
    commit(&inner, &["add", "a.txt"]);
    commit(&inner, &["commit", "-qm", "a"]);
    commit(&root, &["add", "inner"]);
    commit(&root, &["commit", "-qm", "gitlink"]);
    let (program, marker) = program(&temp);
    fs::write(inner.join(".gitattributes"), "*.txt filter=x\n").unwrap();
    commit(&inner, &["config", "filter.x.clean", &program]);
    commit(&inner, &["config", "core.fsmonitor", &program]);
    commit(&root, &["config", "diff.submodule", "diff"]);
    review(&temp, &root, || {
        // The submodule moves on, and holds a changed file.
        fs::write(inner.join("b.txt"), "b\n").unwrap();
        commit(&inner, &["add", "b.txt"]);
        commit(&inner, &["commit", "-qm", "b"]);
        fs::write(inner.join("a.txt"), "changed\n").unwrap();
        // Setting up ran them; the review must not.
        let _ = fs::remove_file(&marker);
        fs::write(root.join("tracked.txt"), "changed\n").unwrap();
    })
    .await;
    assert!(!marker.exists(), "a submodule program ran");
}

#[tokio::test]
async fn a_hook_runs_nothing() {
    let temp = TempRoot::new("hostile-hook");
    let git = git_executable();
    let root = repository(temp.path(), &git);
    let (program, marker) = program(&temp);
    let hooks = root.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    fs::copy(&program, hooks.join("post-index-change")).unwrap();
    review(&temp, &root, || {
        fs::write(root.join("tracked.txt"), "changed\n").unwrap();
    })
    .await;
    assert!(!marker.exists(), "the hook ran");
}

/// A folder laid out as a repository of its own, with no `.git` at all.
#[tokio::test]
async fn a_folder_that_is_itself_a_repository_runs_nothing() {
    let temp = TempRoot::new("hostile-bare");
    let git = git_executable();
    let root = temp.path().join("bare");
    let made = [
        "init".to_owned(),
        "-q".to_owned(),
        "--bare".to_owned(),
        root.display().to_string(),
    ];
    run_git(&git, temp.path(), made.map(Into::into).to_vec());
    let (program, marker) = program(&temp);
    let config = root.join("config");
    let mut text = fs::read_to_string(&config).unwrap();
    text = text.replace("bare = true", "bare = false\n\tworktree = .");
    text.push_str(&format!(
        "[core]\n\tfsmonitor = {program}\n[filter \"x\"]\n\tclean = {program}\n"
    ));
    fs::write(config, text).unwrap();
    fs::write(root.join(".gitattributes"), "*.txt filter=x\n").unwrap();
    review(&temp, &root, || {
        fs::write(root.join("tracked.txt"), "changed\n").unwrap();
    })
    .await;
    assert!(!marker.exists(), "a folder's program ran");
}
