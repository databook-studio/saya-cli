//! A state folder used for the first time: everything that opens the artifacts
//! root at that moment must succeed, whichever of them creates it.

use std::{sync::Barrier, thread};

use saya_harness::coding::snapshot::SnapshotArtifacts;
use saya_types::SnapshotId;

use super::super::support::TempRoot;
use super::fixtures::artifacts_root;

const OPENERS: usize = 8;
const ROUNDS: usize = 200;

#[test]
fn a_brand_new_artifacts_root_opens_for_everyone_at_once() {
    for round in 0..ROUNDS {
        let temp = TempRoot::new("first-open");
        let root = artifacts_root(&temp);
        let barrier = Barrier::new(OPENERS);
        thread::scope(|scope| {
            for opener in 0..OPENERS {
                let (root, barrier) = (&root, &barrier);
                scope.spawn(move || {
                    barrier.wait();
                    let artifacts = SnapshotArtifacts::open(root)
                        .unwrap_or_else(|error| panic!("round {round}: open: {error}"));
                    let id = SnapshotId::parse(&format!("first-{opener}")).unwrap();
                    artifacts
                        .begin(&id)
                        .unwrap_or_else(|error| panic!("round {round}: begin: {error}"));
                });
            }
        });
    }
}

/// The same between two processes, as two sessions started together on a new
/// machine are.
#[test]
fn two_processes_can_open_a_brand_new_artifacts_root_at_once() {
    const CHILD: &str = "SAYA_TEST_FIRST_OPEN_ROOT";
    if let Some(root) = std::env::var_os(CHILD) {
        let root = std::path::PathBuf::from(root);
        for round in 0..ROUNDS {
            // Both wait for the round's folder, so they open it together.
            let folder = root.join(round.to_string());
            let waiting = std::time::Instant::now();
            while !folder.exists() {
                assert!(waiting.elapsed().as_secs() < 30, "no round {round}");
                std::thread::yield_now();
            }
            SnapshotArtifacts::open(&folder.join("artifacts"))
                .unwrap_or_else(|error| panic!("round {round}: {error}"));
        }
        return;
    }
    let temp = TempRoot::new("first-open-two");
    let spawn = || {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg("snapshot_capture::first_open::two_processes_can_open_a_brand_new_artifacts_root_at_once")
            .env(CHILD, temp.path())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut children = [spawn(), spawn()];
    for round in 0..ROUNDS {
        // Published by rename, so a child never sees a half-made parent.
        let staged = temp.path().join(format!("{round}.stage"));
        std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
            .create(&staged)
            .unwrap();
        std::fs::rename(&staged, temp.path().join(round.to_string())).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    for child in &mut children {
        assert!(child.wait().unwrap().success(), "an opener failed");
    }
}
