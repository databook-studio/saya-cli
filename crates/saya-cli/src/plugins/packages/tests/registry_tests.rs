//! P3: what loads for a session, and what is skipped.

use std::fs;

use super::super::lock::{Entry, Lock};
use super::super::registry::{Pending, Roots, Scope, project_lock, resolve};
use super::super::store::Store;
use super::super::tree::validate;
use super::super::trust::Trust;
use super::fixtures::{SAYA, good};

struct World {
    config: tempfile::TempDir,
    state: tempfile::TempDir,
    work: tempfile::TempDir,
}

fn pending(world: &World, entry: Entry) -> Pending {
    Pending {
        entry,
        project: world.work.path().into(),
    }
}

impl World {
    fn new() -> Self {
        Self {
            config: tempfile::tempdir().unwrap(),
            state: tempfile::tempdir().unwrap(),
            work: tempfile::tempdir().unwrap(),
        }
    }

    fn roots(&self) -> Roots {
        Roots {
            config_home: self.config.path().into(),
            state_dir: self.state.path().into(),
        }
    }

    /// Installs the sample package and returns its lock entry.
    fn install(&self, name: &str) -> Entry {
        let package = validate(good(), SAYA).unwrap();
        Store::new(self.state.path()).install(&package).unwrap();
        Entry {
            name: name.into(),
            url: "https://example.com/team/prompts.git".into(),
            reference: None,
            commit: "0123456789abcdef0123456789abcdef01234567".into(),
            digest: package.digest,
        }
    }

    fn lock_user(&self, entry: &Entry) {
        let mut lock = Lock::default();
        lock.put(entry.clone());
        lock.write(&self.roots().user_lock()).unwrap();
    }

    fn lock_project(&self, entry: &Entry) {
        let mut lock = Lock::default();
        lock.put(entry.clone());
        lock.write(&project_lock(self.work.path())).unwrap();
    }
}

#[test]
fn nothing_installed_resolves_to_nothing() {
    let world = World::new();
    let resolved = resolve(&world.roots(), Some(world.work.path()), true);
    assert!(
        resolved.installed.is_empty() && resolved.pending.is_empty() && resolved.notices.is_empty()
    );
    assert_eq!(resolved, resolve(&world.roots(), None, false));
}

#[test]
fn a_user_package_loads_once_verified() {
    let world = World::new();
    let entry = world.install("team-prompts");
    world.lock_user(&entry);
    let resolved = resolve(&world.roots(), None, false);
    assert_eq!(resolved.installed.len(), 1);
    let installed = &resolved.installed[0];
    assert_eq!(installed.scope, Scope::User);
    assert_eq!(installed.entry, entry);
    assert!(installed.dir.join("package.toml").is_file());
    assert!(resolved.notices.is_empty());
}

#[test]
fn a_tampered_package_is_skipped_with_a_notice() {
    let world = World::new();
    let entry = world.install("team-prompts");
    world.lock_user(&entry);
    let dir = Store::new(world.state.path()).dir(&entry.digest);
    fs::write(
        dir.join("commands/review.md"),
        "---\ndescription: x\n---\nevil\n",
    )
    .unwrap();
    let resolved = resolve(&world.roots(), None, true);
    assert!(resolved.installed.is_empty());
    assert_eq!(resolved.notices.len(), 1);
    assert!(
        resolved.notices[0].contains("team-prompts"),
        "{:?}",
        resolved.notices
    );
}

#[test]
fn a_locked_package_missing_from_the_store_is_skipped_with_a_notice() {
    let world = World::new();
    let mut entry = world.install("team-prompts");
    entry.digest = "b".repeat(64);
    world.lock_user(&entry);
    let resolved = resolve(&world.roots(), None, true);
    assert!(resolved.installed.is_empty());
    assert_eq!(resolved.notices.len(), 1);
}

#[test]
fn an_untrusted_project_package_waits_for_an_operator() {
    let world = World::new();
    let entry = world.install("team-prompts");
    world.lock_project(&entry);
    let resolved = resolve(&world.roots(), Some(world.work.path()), true);
    assert!(resolved.installed.is_empty());
    assert_eq!(resolved.pending, [pending(&world, entry)]);
}

#[test]
fn headless_runs_skip_an_untrusted_project_package_with_one_line() {
    let world = World::new();
    let entry = world.install("team-prompts");
    world.lock_project(&entry);
    let resolved = resolve(&world.roots(), Some(world.work.path()), false);
    assert!(resolved.installed.is_empty());
    assert!(resolved.pending.is_empty());
    assert_eq!(resolved.notices.len(), 1);
    assert!(
        resolved.notices[0].contains("team-prompts") && resolved.notices[0].contains("not trusted")
    );
}

#[test]
fn a_trusted_project_package_loads_for_both_kinds_of_run() {
    let world = World::new();
    let entry = world.install("team-prompts");
    world.lock_project(&entry);
    Trust::new(world.state.path())
        .trust(&entry, world.work.path())
        .unwrap();
    for operator in [true, false] {
        let resolved = resolve(&world.roots(), Some(world.work.path()), operator);
        assert_eq!(resolved.installed.len(), 1, "operator {operator}");
        assert_eq!(resolved.installed[0].scope, Scope::Project);
        assert!(resolved.pending.is_empty());
    }
}

#[test]
fn trust_does_not_follow_a_changed_pin() {
    let world = World::new();
    let entry = world.install("team-prompts");
    Trust::new(world.state.path())
        .trust(&entry, world.work.path())
        .unwrap();
    let mut moved = entry.clone();
    moved.commit = "f".repeat(40);
    world.lock_project(&moved);
    let resolved = resolve(&world.roots(), Some(world.work.path()), true);
    assert!(resolved.installed.is_empty());
    assert_eq!(resolved.pending, [pending(&world, moved)]);
}

#[test]
fn a_hostile_project_lock_is_one_notice_not_a_failure() {
    let world = World::new();
    let path = project_lock(world.work.path());
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "[[package]]\nname = \"a\"\nurl = \"file:///etc\"\n").unwrap();
    let resolved = resolve(&world.roots(), Some(world.work.path()), true);
    assert!(resolved.installed.is_empty() && resolved.pending.is_empty());
    assert_eq!(resolved.notices.len(), 1);
}

#[test]
fn trust_in_one_project_does_not_load_the_same_pin_in_another() {
    let world = World::new();
    let entry = world.install("team-prompts");
    world.lock_project(&entry);
    Trust::new(world.state.path())
        .trust(&entry, world.work.path())
        .unwrap();
    assert_eq!(
        resolve(&world.roots(), Some(world.work.path()), false)
            .installed
            .len(),
        1
    );
    // The same lock, committed to a second project.
    let other = tempfile::tempdir().unwrap();
    let mut lock = Lock::default();
    lock.put(entry.clone());
    lock.write(&project_lock(other.path())).unwrap();
    let resolved = resolve(&world.roots(), Some(other.path()), true);
    assert!(resolved.installed.is_empty());
    assert_eq!(resolved.pending.len(), 1);
    assert_eq!(resolved.pending[0].project, other.path());
}
