//! A repository chooses what `.saya` is. A symbolic link there must never make
//! a project operation read or write outside the workspace.

use std::fs;
use std::os::unix::fs::symlink;

use super::super::fetch::{Fetcher, Source};
use super::super::lock::{Entry, Lock};
use super::super::ops::{self, OpError, Outcome};
use super::super::registry::{Roots, Scope};
use super::fixtures::SAYA;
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

    fn plan(&self) -> ops::AddPlan {
        let source = Source {
            url: PUBLIC.into(),
            reference: None,
        };
        ops::plan_add(&self.fetcher(), source, SAYA).unwrap()
    }

    /// The user's lock holds one entry; `.saya` links to the config home, so
    /// the project lock path resolves onto the user's lock.
    fn user_lock_with_a_package(&self) -> Vec<u8> {
        ops::install(&self.roots(), Scope::User, None, &self.plan()).unwrap();
        fs::read(self.roots().user_lock()).unwrap()
    }
}

fn link_saya_folder(world: &World) {
    symlink(world.config.path(), world.work.path().join(".saya")).unwrap();
}

#[test]
fn a_symlinked_saya_folder_is_refused_for_install_and_writes_nothing() {
    let world = World::new();
    let before = world.user_lock_with_a_package();
    link_saya_folder(&world);
    let error = ops::install(
        &world.roots(),
        Scope::Project,
        Some(world.work.path()),
        &world.plan(),
    )
    .unwrap_err();
    assert_eq!(error, OpError::SymlinkedProjectState);
    assert_eq!(fs::read(world.roots().user_lock()).unwrap(), before);
}

#[test]
fn a_symlinked_saya_folder_is_refused_for_remove_update_and_apply() {
    let world = World::new();
    let before = world.user_lock_with_a_package();
    link_saya_folder(&world);
    let work = Some(world.work.path());
    assert_eq!(
        ops::remove(&world.roots(), Scope::Project, work, "team-prompts"),
        Err(OpError::SymlinkedProjectState)
    );
    assert_eq!(
        ops::plan_update(
            &world.roots(),
            Scope::Project,
            work,
            &world.fetcher(),
            "team-prompts",
            SAYA
        )
        .unwrap_err(),
        OpError::SymlinkedProjectState
    );
    let Outcome::UpToDate(old) = ops::plan_update(
        &world.roots(),
        Scope::User,
        None,
        &world.fetcher(),
        "team-prompts",
        SAYA,
    )
    .unwrap() else {
        panic!("up to date")
    };
    let plan = ops::UpdatePlan {
        scope: Scope::Project,
        old,
        new: world.plan(),
        changes: Vec::new(),
    };
    assert_eq!(
        ops::apply_update(&world.roots(), work, &plan),
        Err(OpError::SymlinkedProjectState)
    );
    assert_eq!(fs::read(world.roots().user_lock()).unwrap(), before);
}

#[test]
fn a_symlinked_saya_folder_is_one_problem_line_in_rows() {
    let world = World::new();
    world.user_lock_with_a_package();
    link_saya_folder(&world);
    let (rows, problems) = ops::rows(&world.roots(), Some(world.work.path()));
    assert_eq!(rows.len(), 1, "only the user's own package is listed");
    assert_eq!(rows[0].scope, Scope::User);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("symbolic link"), "{problems:?}");
}

#[test]
fn a_symlinked_project_lock_file_is_refused_on_every_path() {
    let world = World::new();
    let before = world.user_lock_with_a_package();
    fs::create_dir(world.work.path().join(".saya")).unwrap();
    symlink(
        world.roots().user_lock(),
        world.work.path().join(".saya/packages.toml"),
    )
    .unwrap();
    let work = Some(world.work.path());
    assert_eq!(
        ops::install(&world.roots(), Scope::Project, work, &world.plan()).unwrap_err(),
        OpError::SymlinkedProjectState
    );
    assert_eq!(
        ops::remove(&world.roots(), Scope::Project, work, "team-prompts"),
        Err(OpError::SymlinkedProjectState)
    );
    let (_, problems) = ops::rows(&world.roots(), work);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(fs::read(world.roots().user_lock()).unwrap(), before);
    let _ = (Lock::default(), None::<Entry>);
}
