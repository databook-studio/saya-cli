//! P2: hooks, attributes and smudge filters can never run. The control arm
//! proves the hostile settings are live: a plain clone with them fires both.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::super::fetch::{Fetcher, Source};
use super::repo_fixture::{Repo, git_with};

struct Hostile {
    config: Vec<String>,
    smudge_sentinel: std::path::PathBuf,
    hook_sentinel: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

fn hostile() -> Hostile {
    let dir = tempfile::tempdir().unwrap();
    let hooks = dir.path().join("hooks");
    fs::create_dir(&hooks).unwrap();
    let hook_sentinel = dir.path().join("hook-ran");
    let smudge_sentinel = dir.path().join("smudge-ran");
    for hook in [
        "post-checkout",
        "reference-transaction",
        "pre-auto-gc",
        "post-merge",
        "post-update",
    ] {
        let path = hooks.join(hook);
        fs::write(
            &path,
            format!("#!/bin/sh\ntouch '{}'\n", hook_sentinel.display()),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let smudge = format!("touch '{}'; cat", smudge_sentinel.display());
    let config = vec![
        format!("core.hooksPath={}", hooks.display()),
        format!("filter.evil.smudge={smudge}"),
        format!("filter.evil.clean={smudge}"),
        "filter.evil.required=false".to_owned(),
        "gc.auto=1".to_owned(),
        "core.attributesFile=/dev/null".to_owned(),
    ];
    Hostile {
        config,
        smudge_sentinel,
        hook_sentinel,
        _dir: dir,
    }
}

fn hostile_repo() -> Repo {
    let repo = Repo::new();
    repo.good()
        .write(".gitattributes", "* filter=evil\n")
        .write(
            "hooks/post-checkout",
            "#!/bin/sh\ntouch /nonexistent-sentinel\n",
        );
    repo.commit();
    repo
}

#[test]
fn the_control_arm_fires_both_when_a_tree_is_checked_out() {
    let hostile = hostile();
    let repo = hostile_repo();
    let target = tempfile::tempdir().unwrap();
    let dest = target.path().join("clone");
    git_with(
        target.path(),
        &hostile.config,
        &["clone", "--quiet", &repo.url(), dest.to_str().unwrap()],
    );
    assert!(
        hostile.smudge_sentinel.exists(),
        "the smudge filter must be live in the control"
    );
    assert!(
        hostile.hook_sentinel.exists(),
        "the hook must be live in the control"
    );
}

#[test]
fn fetching_runs_no_hook_filter_or_attribute_even_under_hostile_settings() {
    let hostile = hostile();
    let repo = hostile_repo();
    let work = tempfile::tempdir().unwrap();
    let mut fetcher = Fetcher::new(work.path().to_path_buf());
    fetcher.local = true;
    fetcher.extra_config = hostile.config.clone();
    // The tracked `.gitattributes` makes the tree refused; the fetch and the
    // listing ran first, and still touched nothing.
    let _ = fetcher.fetch(&Source {
        url: repo.url(),
        reference: None,
    });
    assert!(!hostile.smudge_sentinel.exists(), "a smudge filter ran");
    assert!(!hostile.hook_sentinel.exists(), "a hook ran");
    assert!(!Path::new("/nonexistent-sentinel").exists());
}

#[test]
fn a_clean_package_under_hostile_settings_fetches_and_runs_nothing() {
    let hostile = hostile();
    let repo = Repo::new();
    repo.good().commit();
    let work = tempfile::tempdir().unwrap();
    let mut fetcher = Fetcher::new(work.path().to_path_buf());
    fetcher.local = true;
    fetcher.extra_config = hostile.config.clone();
    fetcher
        .fetch(&Source {
            url: repo.url(),
            reference: None,
        })
        .expect("fetches");
    assert!(!hostile.smudge_sentinel.exists());
    assert!(!hostile.hook_sentinel.exists());
}
