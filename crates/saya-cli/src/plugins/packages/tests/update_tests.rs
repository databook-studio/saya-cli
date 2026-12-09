//! P6: moving an installed package to what its ref points at now.

use std::fs;

use super::super::fetch::{Fetcher, Source};
use super::super::lock::Lock;
use super::super::ops::{self, Change, Outcome};
use super::super::registry::{Roots, Scope, resolve};
use super::super::store::Store;
use super::super::tree::{File, Kind};
use super::super::trust::Trust;
use super::fixtures::{SAYA, file};
use super::repo_fixture::Repo;

const PUBLIC: &str = "https://example.com/team/prompts.git";

struct World {
    config: tempfile::TempDir,
    state: tempfile::TempDir,
    work: tempfile::TempDir,
    scratch: tempfile::TempDir,
    repo: Repo,
}

impl World {
    fn new() -> Self {
        let repo = Repo::new();
        repo.good().commit();
        Self {
            config: tempfile::tempdir().unwrap(),
            state: tempfile::tempdir().unwrap(),
            work: tempfile::tempdir().unwrap(),
            scratch: tempfile::tempdir().unwrap(),
            repo,
        }
    }

    fn roots(&self) -> Roots {
        Roots {
            config_home: self.config.path().into(),
            state_dir: self.state.path().into(),
        }
    }

    fn fetcher(&self) -> Fetcher {
        Fetcher::serving_for_tests(self.scratch.path().into(), PUBLIC, &self.repo.url())
    }

    fn add(&self, scope: Scope) -> super::super::lock::Entry {
        let source = Source {
            url: PUBLIC.into(),
            reference: Some("main".into()),
        };
        let plan = ops::plan_add(&self.fetcher(), source, SAYA).unwrap();
        ops::install(&self.roots(), scope, Some(self.work.path()), &plan).unwrap()
    }

    fn plan(&self, scope: Scope) -> Outcome {
        ops::plan_update(
            &self.roots(),
            scope,
            Some(self.work.path()),
            &self.fetcher(),
            "team-prompts",
            SAYA,
        )
        .unwrap()
    }
}

fn blob(path: &str, text: &str) -> File {
    File {
        path: path.into(),
        kind: Kind::File,
        bytes: text.as_bytes().to_vec(),
    }
}

#[test]
fn diff_lists_added_removed_and_changed_files_in_path_order() {
    let old = [blob("a.md", "1"), blob("b.md", "1"), blob("c.md", "1")];
    let new = [blob("c.md", "2"), blob("a.md", "1"), blob("d.md", "1")];
    assert_eq!(
        super::super::ops_update::diff(&old, &new),
        [
            Change::Removed("b.md".into()),
            Change::Changed("c.md".into()),
            Change::Added("d.md".into())
        ]
    );
    assert!(super::super::ops_update::diff(&old, &old).is_empty());
}

#[test]
fn an_unchanged_ref_is_up_to_date() {
    let world = World::new();
    let entry = world.add(Scope::User);
    assert_eq!(world.plan(Scope::User), Outcome::UpToDate(entry));
}

#[test]
fn a_moved_ref_plans_the_change_without_writing_anything() {
    let world = World::new();
    let old = world.add(Scope::User);
    world
        .repo
        .write("commands/second.md", "---\ndescription: d\n---\nbody\n");
    let new_commit = world.repo.commit();
    let lock_before = fs::read(world.roots().user_lock()).unwrap();
    let Outcome::Plan(plan) = world.plan(Scope::User) else {
        panic!("a plan")
    };
    assert_eq!(plan.old, old);
    assert_eq!(plan.new.commit, new_commit);
    assert_eq!(plan.changes, [Change::Added("commands/second.md".into())]);
    assert_eq!(fs::read(world.roots().user_lock()).unwrap(), lock_before);
    assert!(
        Store::new(world.state.path())
            .verify(&plan.new.package.digest)
            .is_err()
    );
}

#[test]
fn applying_re_pins_loads_the_new_files_and_keeps_the_old_ones() {
    let world = World::new();
    let old = world.add(Scope::User);
    world
        .repo
        .write("commands/second.md", "---\ndescription: d\n---\nbody\n");
    let new_commit = world.repo.commit();
    let Outcome::Plan(plan) = world.plan(Scope::User) else {
        panic!("a plan")
    };
    let entry = ops::apply_update(&world.roots(), Some(world.work.path()), &plan).unwrap();
    assert_eq!(entry.commit, new_commit);
    assert_eq!(entry.reference.as_deref(), Some("main"));
    assert_eq!(entry.name, "team-prompts");
    let lock = Lock::read(&world.roots().user_lock()).unwrap();
    assert_eq!(lock.entries, std::slice::from_ref(&entry));
    Store::new(world.state.path())
        .verify(&entry.digest)
        .unwrap();
    assert!(
        Store::new(world.state.path()).verify(&old.digest).is_ok(),
        "the old files stay: another project may pin them"
    );
    assert_eq!(resolve(&world.roots(), None, false).installed.len(), 1);
}

#[test]
fn a_project_update_moves_the_trust_with_the_pin() {
    let world = World::new();
    let old = world.add(Scope::Project);
    world
        .repo
        .write("commands/second.md", "---\ndescription: d\n---\nbody\n");
    world.repo.commit();
    let Outcome::Plan(plan) = world.plan(Scope::Project) else {
        panic!("a plan")
    };
    let entry = ops::apply_update(&world.roots(), Some(world.work.path()), &plan).unwrap();
    let trust = Trust::new(world.state.path());
    assert!(trust.is_trusted(&entry, world.work.path()));
    assert!(!trust.is_trusted(&old, world.work.path()));
    assert_eq!(
        resolve(&world.roots(), Some(world.work.path()), false)
            .installed
            .len(),
        1
    );
}

#[test]
fn an_update_that_turns_the_package_invalid_is_refused_and_keeps_the_old_pin() {
    let world = World::new();
    let old = world.add(Scope::User);
    world.repo.write("skills/review/run.sh", "echo hi");
    world.repo.commit();
    let error = ops::plan_update(
        &world.roots(),
        Scope::User,
        None,
        &world.fetcher(),
        "team-prompts",
        SAYA,
    )
    .unwrap_err();
    assert!(matches!(error, ops::OpError::Fetch(_)), "{error:?}");
    assert_eq!(
        Lock::read(&world.roots().user_lock()).unwrap().entries,
        std::slice::from_ref(&old)
    );
    Store::new(world.state.path()).verify(&old.digest).unwrap();
}

#[test]
fn updating_a_package_that_is_not_installed_is_an_error() {
    let world = World::new();
    let error = ops::plan_update(
        &world.roots(),
        Scope::User,
        None,
        &world.fetcher(),
        "nope",
        SAYA,
    )
    .unwrap_err();
    assert_eq!(error, ops::OpError::NotInstalled("nope".into()));
}

#[test]
fn a_tampered_old_copy_still_updates_and_lists_every_file_as_new() {
    let world = World::new();
    let old = world.add(Scope::User);
    let dir = Store::new(world.state.path()).dir(&old.digest);
    fs::write(dir.join("commands/review.md"), "tampered").unwrap();
    world
        .repo
        .write("commands/second.md", "---\ndescription: d\n---\nbody\n");
    world.repo.commit();
    let Outcome::Plan(plan) = world.plan(Scope::User) else {
        panic!("a plan")
    };
    assert!(
        plan.changes.iter().all(|c| matches!(c, Change::Added(_))),
        "{:?}",
        plan.changes
    );
    let entry = ops::apply_update(&world.roots(), None, &plan).unwrap();
    Store::new(world.state.path())
        .verify(&entry.digest)
        .unwrap();
    let _ = file("x", "y");
}

#[test]
fn a_package_that_changes_its_name_is_refused() {
    let world = World::new();
    world.add(Scope::User);
    world.repo.write(
        "package.toml",
        &super::fixtures::MANIFEST.replace("team-prompts", "renamed"),
    );
    world.repo.commit();
    let error = ops::plan_update(
        &world.roots(),
        Scope::User,
        None,
        &world.fetcher(),
        "team-prompts",
        SAYA,
    )
    .unwrap_err();
    assert_eq!(error, ops::OpError::Renamed("renamed".into()));
}
