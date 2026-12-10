//! Linux's defined behaviour for host confinement: the probe decides, per
//! host, and both outcomes are pinned. A host that cannot prove Landlock and
//! the user+network namespace is refused with the failed required checks
//! named, and a refusal never yields a spawn. A host that proves it hands out
//! a spawn that really confines: a write inside the root lands, a write
//! outside it is denied. `SAYA_REQUIRE_LANDLOCK=1` turns the refusal arm
//! into a failure, for a host that is expected to prove.
#![cfg(target_os = "linux")]

use std::path::Path;

use saya_harness::runner::sandbox::{RunSandbox, SandboxProvision};

use crate::support::TempRoot;

#[test]
fn the_probe_outcome_is_honoured_on_this_host() {
    let temp = TempRoot::new("linux-confinement");
    let root = temp.path().join("checkout");
    std::fs::create_dir(&root).unwrap();
    let sandbox = RunSandbox::new([root.clone()], std::iter::empty()).unwrap();
    let provision = sandbox
        .prepare(Path::new("/bin"))
        .expect("the probe answers rather than erroring");
    match &provision {
        SandboxProvision::Refused(report) => {
            assert!(
                provision.spawn().is_none(),
                "a refusal never yields a spawn"
            );
            assert!(!report.proves_runner(), "a refusal is not a proof");
            let failed = report.failed_required();
            assert!(
                !failed.is_empty(),
                "a refusal names the required check that failed:\n{}",
                report.render()
            );
            assert!(
                std::env::var("SAYA_REQUIRE_LANDLOCK").as_deref() != Ok("1"),
                "SAYA_REQUIRE_LANDLOCK=1 forbids a refused probe; failed: {failed:?}"
            );
            eprintln!("skipping the confinement arm: probe refused ({failed:?})");
        }
        SandboxProvision::Proven { spawn, report } => {
            assert!(report.proves_runner());
            assert!(report.failed_required().is_empty());
            let inside = root.join("inside.txt");
            let outside = temp.path().join("outside.txt");
            let script = format!(
                "echo ok > '{}'; echo no > '{}'",
                inside.display(),
                outside.display()
            );
            let status = spawn
                .command(Path::new("/bin/sh"))
                .args(["-c", &script])
                .status()
                .expect("the confined shell runs");
            assert!(
                !status.success(),
                "the write outside the root fails the script"
            );
            assert_eq!(
                std::fs::read_to_string(&inside).unwrap_or_default().trim(),
                "ok",
                "a write inside the root lands"
            );
            assert!(!outside.exists(), "a write outside the root is denied");
        }
    }
}
