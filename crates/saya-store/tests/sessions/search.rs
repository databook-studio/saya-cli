use super::*;
use saya_store::SearchBounds;
use std::time::{Duration, Instant};

fn seeded(label: &str) -> (std::path::PathBuf, FsSessionStore) {
    let root = temp_root(label);
    let store = FsSessionStore::new(&root);
    block_on(async {
        for id in ["a", "b", "c"] {
            store
                .save(RedactedSession {
                    id: id.into(),
                    turns: vec![RedactedTurn {
                        user: "needle".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .await
                .unwrap();
        }
    });
    (root, store)
}

fn bounds() -> SearchBounds {
    SearchBounds {
        max_files: 100,
        max_bytes: 1 << 20,
        deadline: Instant::now() + Duration::from_secs(10),
    }
}

fn run(store: &FsSessionStore, bounds: SearchBounds, stop: bool) -> (usize, bool) {
    let outcome = store
        .search("NEEDLE", 50, bounds, &|_| true, &|| stop)
        .unwrap();
    (outcome.hits.len(), outcome.truncated)
}

#[test]
fn each_bound_and_a_cancel_stop_the_scan_and_say_so() {
    let (root, store) = seeded("search-bounds");
    assert_eq!(run(&store, bounds(), false), (3, false));
    let files = SearchBounds {
        max_files: 2,
        ..bounds()
    };
    assert_eq!(run(&store, files, false), (2, true));
    let bytes = SearchBounds {
        max_bytes: 1,
        ..bounds()
    };
    assert_eq!(run(&store, bytes, false), (1, true));
    let late = SearchBounds {
        deadline: Instant::now(),
        ..bounds()
    };
    assert_eq!(run(&store, late, false), (0, true));
    assert_eq!(run(&store, bounds(), true), (0, true));
    std::fs::remove_dir_all(root).unwrap();
}

/// A stop that arrives while the folder is still being listed ends the search
/// there: not one chat is read for it.
#[test]
fn a_stop_is_heard_while_the_saved_chats_are_listed() {
    let (root, store) = seeded("search-listing");
    let asked = std::cell::Cell::new(0);
    // Yes once, then no: only a listing that asks can hear it in time.
    let stop = || {
        asked.set(asked.get() + 1);
        asked.get() == 2
    };
    let outcome = store
        .search("needle", 50, bounds(), &|_| true, &stop)
        .unwrap();
    assert_eq!((outcome.hits.len(), outcome.truncated), (0, true));
    assert_eq!(asked.get(), 2, "nothing is asked after the stop");
    std::fs::remove_dir_all(root).unwrap();
}

/// A search reads only: a file that is not a record stays where it is.
#[test]
fn a_broken_record_is_skipped_and_left_alone() {
    let (root, store) = seeded("search-broken");
    std::fs::write(root.join("bad.json"), "{ needle").unwrap();
    assert_eq!(run(&store, bounds(), false).0, 3);
    assert!(root.join("bad.json").exists());
    std::fs::remove_dir_all(root).unwrap();
}
