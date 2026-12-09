//! The lock holds at most `MAX_LOCK_ENTRIES`: an add past it is refused whole,
//! so the lock never reaches a state `Lock::read` refuses.

use std::fs;

use super::super::limits::MAX_LOCK_ENTRIES;
use super::super::lock::{Entry, Lock};
use super::super::ops;
use super::super::registry::{Scope, project_lock};
use super::ops_tests::{Home, repo};

fn filler(n: usize) -> Entry {
    Entry {
        name: format!("filler-{n:02}"),
        url: "https://example.com/other/filler.git".into(),
        reference: None,
        commit: "a".repeat(40),
        digest: format!("{n:064x}"),
    }
}

fn full_lock() -> Lock {
    let mut lock = Lock::default();
    (0..MAX_LOCK_ENTRIES).for_each(|n| lock.put(filler(n)));
    lock
}

#[test]
fn a_distinct_add_at_the_limit_is_refused_and_changes_nothing() {
    for scope in [Scope::User, Scope::Project] {
        let home = Home::new();
        let (repo, _) = repo();
        let plan = home.plan(&repo, None).unwrap();
        let path = match scope {
            Scope::User => home.roots().user_lock(),
            Scope::Project => project_lock(home.work.path()),
        };
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        full_lock().write(&path).unwrap();
        let before = fs::read(&path).unwrap();
        let error = ops::install(&home.roots(), scope, Some(home.work.path()), &plan)
            .expect_err("the lock is full");
        assert!(error.to_string().contains("32"), "{error}");
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(Lock::read(&path).unwrap().entries.len(), MAX_LOCK_ENTRIES);
        assert!(!home.state.path().join("packages").exists());
    }
}

#[test]
fn the_lock_never_writes_more_than_it_reads() {
    let mut lock = full_lock();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("packages.toml");
    lock.write(&path).unwrap();
    lock.put(Entry {
        commit: "b".repeat(40),
        ..filler(0)
    });
    lock.write(&path).expect("updating an entry at the limit");
    lock.put(filler(99));
    assert!(lock.write(&path).is_err());
    assert_eq!(Lock::read(&path).unwrap().entries.len(), MAX_LOCK_ENTRIES);
}
