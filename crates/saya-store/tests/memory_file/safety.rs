use saya_store::{MemoryError, MemoryScope};

use super::support::Home;

#[test]
fn an_unreadable_or_oversize_file_is_never_overwritten() {
    for content in [vec![0xff, 0xfe, 0x00], vec![b'a'; 256 * 1024 + 1]] {
        let home = Home::new("broken");
        std::fs::write(home.0.join("MEMORY.md"), &content).unwrap();
        assert!(matches!(home.file().items(), Err(MemoryError::Unreadable)));
        assert!(
            home.file()
                .add(&MemoryScope::Everywhere, "x", None)
                .is_err()
        );
        assert_eq!(std::fs::read(home.0.join("MEMORY.md")).unwrap(), content);
    }
}

#[cfg(unix)]
#[test]
fn a_symlink_is_refused_and_the_file_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new("link");
    let target = home.0.join("elsewhere");
    std::fs::write(&target, "## Everywhere\n- theirs\n").unwrap();
    std::os::unix::fs::symlink(&target, home.0.join("MEMORY.md")).unwrap();
    assert!(home.file().items().is_err());
    assert!(
        home.file()
            .add(&MemoryScope::Everywhere, "x", None)
            .is_err()
    );
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "## Everywhere\n- theirs\n"
    );
    std::fs::remove_file(home.0.join("MEMORY.md")).unwrap();
    home.file()
        .add(&MemoryScope::Everywhere, "x", None)
        .unwrap();
    let mode = std::fs::metadata(home.0.join("MEMORY.md"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn concurrent_writers_lose_nothing() {
    let home = Home::new("race");
    std::thread::scope(|scope| {
        for writer in 0..4 {
            let file = home.file();
            scope.spawn(move || {
                for n in 0..8 {
                    file.add(&MemoryScope::Everywhere, &format!("w{writer} n{n}"), None)
                        .unwrap();
                }
            });
        }
    });
    assert_eq!(home.file().items().unwrap().len(), 32);
}

/// A person is waiting on the change: a lock that stays held is given up on
/// quickly, and nothing is written.
#[test]
fn a_held_lock_is_given_up_on_within_two_seconds() {
    let home = Home::new("held");
    let lock = std::fs::File::create(home.0.join("MEMORY.md.lock")).unwrap();
    lock.lock().unwrap();
    let started = std::time::Instant::now();
    let refused = home.file().add(&MemoryScope::Everywhere, "x", None);
    assert!(matches!(refused, Err(MemoryError::Unwritable)));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    assert!(!home.file().path().exists());
}
