//! P5: the operations every adapter shares, over a local repository.

use std::fs;

use super::super::fetch::{Fetcher, Source};
use super::super::lock::{Entry, Lock};
use super::super::ops::{self, OpError, Status};
use super::super::registry::{Roots, Scope, project_lock, resolve};
use super::super::store::Store;
use super::super::trust::Trust;
use super::fixtures::SAYA;
use super::repo_fixture::Repo;

pub(super) struct Home {
    pub(super) config: tempfile::TempDir,
    pub(super) state: tempfile::TempDir,
    pub(super) work: tempfile::TempDir,
    scratch: tempfile::TempDir,
}

impl Home {
    pub(super) fn new() -> Self {
        Self {
            config: tempfile::tempdir().unwrap(),
            state: tempfile::tempdir().unwrap(),
            work: tempfile::tempdir().unwrap(),
            scratch: tempfile::tempdir().unwrap(),
        }
    }

    pub(super) fn roots(&self) -> Roots {
        Roots {
            config_home: self.config.path().into(),
            state_dir: self.state.path().into(),
        }
    }

    fn fetcher(&self) -> Fetcher {
        Fetcher::local_for_tests(self.scratch.path().into())
    }

    pub(super) fn plan(
        &self,
        repo: &Repo,
        reference: Option<&str>,
    ) -> Result<ops::AddPlan, OpError> {
        let source = Source {
            url: repo.url(),
            reference: reference.map(str::to_owned),
        };
        let mut plan = ops::plan_add(&self.fetcher(), source, SAYA)?;
        // Fetched from the local repository, recorded under a public URL: the
        // lock refuses anything but https and ssh.
        plan.source.url = "https://example.com/team/prompts.git".into();
        Ok(plan)
    }
}

pub(super) fn repo() -> (Repo, String) {
    let repo = Repo::new();
    let commit = repo.good().commit();
    (repo, commit)
}

#[test]
fn an_added_user_package_is_pinned_stored_and_loadable() {
    let home = Home::new();
    let (repo, commit) = repo();
    let plan = home.plan(&repo, Some("main")).unwrap();
    let entry = ops::install(&home.roots(), Scope::User, None, &plan).unwrap();
    assert_eq!(
        (entry.name.as_str(), entry.commit.as_str()),
        ("team-prompts", commit.as_str())
    );
    assert_eq!(entry.reference.as_deref(), Some("main"));
    let lock = Lock::read(&home.roots().user_lock()).unwrap();
    assert_eq!(lock.get("team-prompts"), Some(&entry));
    Store::new(home.state.path()).verify(&entry.digest).unwrap();
    let resolved = resolve(&home.roots(), None, false);
    assert_eq!(resolved.installed.len(), 1);
    assert!(resolved.notices.is_empty());
}

#[test]
fn a_refused_package_installs_nothing() {
    let home = Home::new();
    let repo = Repo::new();
    repo.good()
        .write("skills/review/run.sh", "echo hi")
        .commit();
    let error = home.plan(&repo, None).unwrap_err();
    assert!(matches!(error, OpError::Fetch(_)), "{error:?}");
    assert!(!home.roots().user_lock().exists());
    assert!(!home.state.path().join("packages").exists());
}

#[test]
fn adding_the_same_name_twice_is_refused_and_changes_nothing() {
    let home = Home::new();
    let (repo, _) = repo();
    let plan = home.plan(&repo, None).unwrap();
    ops::install(&home.roots(), Scope::User, None, &plan).unwrap();
    let before = fs::read(home.roots().user_lock()).unwrap();
    let error = ops::install(&home.roots(), Scope::User, None, &plan).unwrap_err();
    assert_eq!(error, OpError::Exists("team-prompts".into()));
    assert_eq!(fs::read(home.roots().user_lock()).unwrap(), before);
}

#[test]
fn a_project_add_is_recorded_trusted_and_needs_a_workspace() {
    let home = Home::new();
    let (repo, _) = repo();
    let plan = home.plan(&repo, None).unwrap();
    assert_eq!(
        ops::install(&home.roots(), Scope::Project, None, &plan),
        Err(OpError::NoWorkspace)
    );
    let entry = ops::install(&home.roots(), Scope::Project, Some(home.work.path()), &plan).unwrap();
    assert!(Trust::new(home.state.path()).is_trusted(&entry, home.work.path()));
    assert!(project_lock(home.work.path()).is_file());
    let headless = resolve(&home.roots(), Some(home.work.path()), false);
    assert_eq!(headless.installed.len(), 1);
}

#[test]
fn remove_unpins_and_never_deletes_the_shared_store() {
    let home = Home::new();
    let (repo, _) = repo();
    let plan = home.plan(&repo, None).unwrap();
    let user = ops::install(&home.roots(), Scope::User, None, &plan).unwrap();
    let project =
        ops::install(&home.roots(), Scope::Project, Some(home.work.path()), &plan).unwrap();
    assert_eq!(user.digest, project.digest);
    ops::remove(
        &home.roots(),
        Scope::User,
        Some(home.work.path()),
        "team-prompts",
    )
    .unwrap();
    ops::remove(
        &home.roots(),
        Scope::Project,
        Some(home.work.path()),
        "team-prompts",
    )
    .unwrap();
    // Another workspace may pin the same digest in a lock this one cannot see.
    Store::new(home.state.path())
        .verify(&user.digest)
        .expect("remove keeps the shared content");
    assert!(!Trust::new(home.state.path()).is_trusted(&project, home.work.path()));
    assert_eq!(
        ops::remove(&home.roots(), Scope::User, None, "team-prompts"),
        Err(OpError::NotInstalled("team-prompts".into()))
    );
}

#[test]
fn rows_say_ok_missing_changed_or_untrusted() {
    let home = Home::new();
    let (repo, _) = repo();
    let plan = home.plan(&repo, None).unwrap();
    let entry = ops::install(&home.roots(), Scope::User, None, &plan).unwrap();
    let (rows, problems) = ops::rows(&home.roots(), Some(home.work.path()));
    assert!(problems.is_empty());
    assert_eq!(rows[0].status, Status::Ok);
    let dir = Store::new(home.state.path()).dir(&entry.digest);
    fs::write(
        dir.join("commands/review.md"),
        "---\ndescription: d\n---\nchanged\n",
    )
    .unwrap();
    assert!(matches!(
        ops::rows(&home.roots(), None).0[0].status,
        Status::Changed(_)
    ));
    Store::new(home.state.path()).remove(&entry.digest).unwrap();
    assert_eq!(ops::rows(&home.roots(), None).0[0].status, Status::Missing);
    let mut lock = Lock::default();
    lock.put(Entry {
        name: "repo-pkg".into(),
        ..entry
    });
    lock.write(&project_lock(home.work.path())).unwrap();
    let (rows, _) = ops::rows(&home.roots(), Some(home.work.path()));
    let project = rows.iter().find(|r| r.scope == Scope::Project).unwrap();
    assert_eq!(project.status, Status::Untrusted);
}

#[test]
fn a_hostile_lock_is_a_problem_line_not_a_failure() {
    let home = Home::new();
    fs::write(
        home.roots().user_lock(),
        "[[package]]\nname = \"x\"\nurl = \"file:///etc\"\n",
    )
    .unwrap();
    let (rows, problems) = ops::rows(&home.roots(), None);
    assert!(rows.is_empty());
    assert_eq!(problems.len(), 1);
}

fn pinned(home: &Home, repo: &Repo) -> Entry {
    let plan = home.plan(repo, None).unwrap();
    Entry {
        name: "team-prompts".into(),
        url: repo.url(),
        reference: None,
        commit: plan.commit,
        digest: plan.package.digest,
    }
}

#[test]
fn trusting_a_pin_fetches_the_commit_and_loads_nothing_before_that() {
    let home = Home::new();
    let (repo, _) = repo();
    let entry = pinned(&home, &repo);
    ops::trust_and_install(
        &home.roots(),
        &home.fetcher(),
        &entry,
        home.work.path(),
        SAYA,
    )
    .unwrap();
    assert!(Trust::new(home.state.path()).is_trusted(&entry, home.work.path()));
    Store::new(home.state.path()).verify(&entry.digest).unwrap();
}

#[test]
fn a_pin_whose_content_differs_is_not_trusted() {
    let home = Home::new();
    let (repo, _) = repo();
    let mut entry = pinned(&home, &repo);
    entry.digest = "b".repeat(64);
    let error = ops::trust_and_install(
        &home.roots(),
        &home.fetcher(),
        &entry,
        home.work.path(),
        SAYA,
    )
    .unwrap_err();
    assert_eq!(error, OpError::DigestChanged);
    assert!(!Trust::new(home.state.path()).is_trusted(&entry, home.work.path()));
    assert!(
        !home
            .state
            .path()
            .join("packages")
            .join(&entry.digest)
            .exists()
    );
}

#[test]
fn a_vanished_commit_is_not_trusted() {
    let home = Home::new();
    let (repo, _) = repo();
    let mut entry = pinned(&home, &repo);
    entry.commit = "f".repeat(40);
    assert!(
        ops::trust_and_install(
            &home.roots(),
            &home.fetcher(),
            &entry,
            home.work.path(),
            SAYA
        )
        .is_err()
    );
    assert!(!Trust::new(home.state.path()).is_trusted(&entry, home.work.path()));
}

#[test]
fn a_pin_in_the_store_that_no_lock_of_the_users_names_is_fetched_not_trusted_blindly() {
    let home = Home::new();
    let (repo, _) = repo();
    let plan = home.plan(&repo, None).unwrap();
    Store::new(home.state.path())
        .install(&plan.package)
        .unwrap();
    // A repository's lock names this digest under a url and commit nobody
    // checked against it.
    let entry = Entry {
        name: "team-prompts".into(),
        url: "https://example.invalid/never/fetched".into(),
        reference: None,
        commit: "f".repeat(40),
        digest: plan.package.digest,
    };
    let strict = Fetcher::new(home.scratch.path().into());
    let result = ops::trust_and_install(&home.roots(), &strict, &entry, home.work.path(), SAYA);
    assert!(
        result.is_err(),
        "the card's url and commit were never verified: {result:?}"
    );
    assert!(!Trust::new(home.state.path()).is_trusted(&entry, home.work.path()));
}

#[test]
fn a_pin_already_in_the_store_is_trusted_without_the_network() {
    let home = Home::new();
    let (repo, _) = repo();
    let plan = home.plan(&repo, None).unwrap();
    Store::new(home.state.path())
        .install(&plan.package)
        .unwrap();
    let entry = Entry {
        name: "team-prompts".into(),
        url: "https://example.invalid/never/fetched".into(),
        reference: None,
        commit: plan.commit,
        digest: plan.package.digest,
    };
    // The user installed this very pin themselves, so the store is the proof.
    let mut lock = Lock::default();
    lock.put(entry.clone());
    lock.write(&home.roots().user_lock()).unwrap();
    let strict = Fetcher::new(home.scratch.path().into());
    ops::trust_and_install(&home.roots(), &strict, &entry, home.work.path(), SAYA).unwrap();
    assert!(Trust::new(home.state.path()).is_trusted(&entry, home.work.path()));
}
