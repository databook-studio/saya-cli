//! P2: fetching from a local bare transport (test-only), and every bound.

use std::time::Duration;

use super::super::fetch::{FetchError, Fetcher, Source};
use super::super::refusal::Refusal;
use super::super::tree::validate;
use super::fixtures::SAYA;
use super::repo_fixture::{Repo, git, scratch_entries};

fn fetcher(work: &std::path::Path) -> Fetcher {
    let mut fetcher = Fetcher::new(work.to_path_buf());
    fetcher.local = true;
    fetcher
}

fn source(repo: &Repo, reference: Option<&str>) -> Source {
    Source {
        url: repo.url(),
        reference: reference.map(str::to_owned),
    }
}

#[test]
fn a_ref_resolves_to_a_full_commit_and_its_files_validate() {
    let repo = Repo::new();
    let commit = repo.good().commit();
    let work = tempfile::tempdir().unwrap();
    let fetched = fetcher(work.path())
        .fetch(&source(&repo, None))
        .expect("fetches");
    assert_eq!(fetched.commit, commit);
    let package = validate(fetched.files, SAYA).expect("valid");
    assert_eq!(package.commands[0].name, "review");
}

#[test]
fn a_branch_a_tag_and_a_commit_id_are_all_refs() {
    let repo = Repo::new();
    let first = repo.good().commit();
    git(repo.path(), &["tag", "v1"]);
    git(repo.path(), &["branch", "side"]);
    repo.write("commands/second.md", "---\ndescription: d\n---\nbody\n");
    let second = repo.commit();
    let work = tempfile::tempdir().unwrap();
    let fetch = |reference| {
        fetcher(work.path())
            .fetch(&source(&repo, Some(reference)))
            .unwrap()
            .commit
    };
    assert_eq!(fetch("v1"), first);
    assert_eq!(fetch("side"), first);
    assert_eq!(fetch("main"), second);
}

#[test]
fn a_missing_ref_is_an_error_and_leaves_no_scratch() {
    let repo = Repo::new();
    repo.good().commit();
    let work = tempfile::tempdir().unwrap();
    let error = fetcher(work.path())
        .fetch(&source(&repo, Some("nope")))
        .unwrap_err();
    assert!(matches!(error, FetchError::Git(_)), "{error:?}");
    assert!(scratch_entries(work.path()).is_empty());
}

#[test]
fn a_successful_fetch_leaves_no_scratch() {
    let repo = Repo::new();
    repo.good().commit();
    let work = tempfile::tempdir().unwrap();
    fetcher(work.path()).fetch(&source(&repo, None)).unwrap();
    assert!(scratch_entries(work.path()).is_empty());
}

#[test]
fn refused_url_forms_never_start_git() {
    let work = tempfile::tempdir().unwrap();
    // Without the test switch, a local URL is refused like any other.
    let repo = Repo::new();
    repo.good().commit();
    let strict = Fetcher::new(work.path().to_path_buf());
    for url in [
        repo.url(),
        "http://example.com/a/b".into(),
        "ext::sh -c x".into(),
        "--upload-pack=x".into(),
    ] {
        let source = Source {
            url,
            reference: None,
        };
        assert!(matches!(strict.fetch(&source), Err(FetchError::Source(_))));
    }
    let bad_ref = Source {
        url: "https://example.com/a/b".into(),
        reference: Some("--upload-pack=x".into()),
    };
    assert!(matches!(strict.fetch(&bad_ref), Err(FetchError::Source(_))));
    assert!(scratch_entries(work.path()).is_empty());
}

#[test]
fn a_symlink_or_an_executable_file_is_refused_from_the_listing() {
    use std::os::unix::fs::PermissionsExt;
    let work = tempfile::tempdir().unwrap();
    for executable in [false, true] {
        let repo = Repo::new();
        repo.good();
        if executable {
            repo.write("commands/run.md", "---\ndescription: d\n---\nb\n");
            let path = repo.path().join("commands/run.md");
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        } else {
            let link = repo.path().join("commands/link.md");
            std::os::unix::fs::symlink("/etc/passwd", link).unwrap();
        }
        repo.commit();
        let error = fetcher(work.path())
            .fetch(&source(&repo, None))
            .unwrap_err();
        let expected = if executable {
            matches!(error, FetchError::Tree(Refusal::Executable { .. }))
        } else {
            matches!(error, FetchError::Tree(Refusal::Symlink { .. }))
        };
        assert!(expected, "executable={executable}: {error:?}");
    }
}

#[test]
fn an_oversize_blob_and_too_many_files_are_refused_from_the_listing() {
    let work = tempfile::tempdir().unwrap();
    let repo = Repo::new();
    repo.good()
        .write("skills/review/big.md", &"a".repeat(70_000))
        .commit();
    let error = fetcher(work.path())
        .fetch(&source(&repo, None))
        .unwrap_err();
    assert!(
        matches!(error, FetchError::Tree(Refusal::FileTooLarge { .. })),
        "{error:?}"
    );
    let many = Repo::new();
    many.good();
    for n in 0..260 {
        many.write(&format!("skills/review/f{n}.md"), "x");
    }
    many.commit();
    let error = fetcher(work.path())
        .fetch(&source(&many, None))
        .unwrap_err();
    assert!(
        matches!(error, FetchError::Tree(Refusal::TooManyFiles(_))),
        "{error:?}"
    );
}

#[test]
fn a_git_named_path_in_the_tree_is_refused() {
    let work = tempfile::tempdir().unwrap();
    let repo = Repo::new();
    repo.good()
        .write(".gitattributes", "* filter=evil\n")
        .commit();
    let error = fetcher(work.path())
        .fetch(&source(&repo, None))
        .unwrap_err();
    assert!(
        matches!(error, FetchError::Tree(Refusal::BadPath { .. })),
        "{error:?}"
    );
}

#[test]
fn a_pack_over_the_cap_is_stopped() {
    let repo = Repo::new();
    repo.good().commit();
    let work = tempfile::tempdir().unwrap();
    let small = fetcher(work.path()).with_limits(Duration::from_secs(30), 1);
    assert_eq!(
        small.fetch(&source(&repo, None)).unwrap_err(),
        FetchError::PackTooLarge
    );
    assert!(scratch_entries(work.path()).is_empty());
}

#[test]
fn a_fetch_past_its_deadline_is_killed() {
    let repo = Repo::new();
    repo.good().commit();
    let work = tempfile::tempdir().unwrap();
    let slow = fetcher(work.path()).with_limits(Duration::ZERO, 1 << 20);
    assert_eq!(
        slow.fetch(&source(&repo, None)).unwrap_err(),
        FetchError::Timeout
    );
    assert!(scratch_entries(work.path()).is_empty());
}

#[test]
fn a_submodule_entry_is_refused() {
    let repo = Repo::new();
    repo.good();
    git(repo.path(), &["add", "-A"]);
    let sha = "0123456789abcdef0123456789abcdef01234567";
    let cacheinfo = format!("160000,{sha},skills/vendor");
    git(
        repo.path(),
        &["update-index", "--add", "--cacheinfo", &cacheinfo],
    );
    git(
        repo.path(),
        &["-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "s"],
    );
    let work = tempfile::tempdir().unwrap();
    let error = fetcher(work.path())
        .fetch(&source(&repo, None))
        .unwrap_err();
    assert!(
        matches!(error, FetchError::Tree(Refusal::Submodule { .. })),
        "{error:?}"
    );
}

#[test]
fn a_tree_dag_listing_stops_at_the_cap_quickly_and_writes_little() {
    use std::time::Instant;
    let repo = Repo::new();
    // 100^5 paths, from a pack of a few kilobytes.
    repo.dag(100, 5);
    let work = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let error = fetcher(work.path())
        .with_limits(Duration::from_secs(8), 1 << 20)
        .fetch(&source(&repo, None))
        .unwrap_err();
    assert_eq!(
        error,
        FetchError::Tree(Refusal::ListingTooLarge),
        "the listing is refused at the cap, not left to the clock"
    );
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
    assert!(scratch_entries(work.path()).is_empty());
}
