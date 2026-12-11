//! Linux's defined behaviour for host confinement: the probe decides, per
//! host, and both outcomes are pinned. A host that cannot prove Landlock and
//! the user+network namespace is refused with the failed required checks
//! named, and a refusal never yields a spawn. A host that proves it hands out
//! a spawn that really confines: a write inside the root lands, a write
//! outside it is denied. `SAYA_REQUIRE_LANDLOCK=1` turns the refusal arm
//! into a failure, for a host that is expected to prove.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};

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

/// Read-only on Linux: a write denial covering the whole root proves, the
/// root stays readable and its programs runnable, a write into it fails and
/// leaves it unchanged, and a second, undenied root stays writable.
#[test]
fn a_whole_root_denial_yields_a_read_only_shell_that_still_runs() {
    let temp = TempRoot::new("linux-read-only");
    let root = temp.path().join("checkout");
    let scratch = temp.path().join("scratch");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&scratch).unwrap();
    std::fs::write(root.join("seed.txt"), "seed\n").unwrap();
    std::fs::write(root.join("tool.sh"), "#!/bin/sh\necho ran\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(root.join("tool.sh"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
    }
    let sandbox = RunSandbox::new([root.clone(), scratch.clone()], std::iter::empty())
        .unwrap()
        .with_write_denied(root.clone())
        .unwrap();
    let dirs = [PathBuf::from("/bin"), PathBuf::from("/usr/bin")];
    let provision = sandbox
        .prepare_with_program_dirs(&dirs)
        .expect("a whole-root denial is expressible, so the probe answers");
    let spawn = match &provision {
        SandboxProvision::Refused(report) => {
            assert!(
                std::env::var("SAYA_REQUIRE_LANDLOCK").as_deref() != Ok("1"),
                "SAYA_REQUIRE_LANDLOCK=1 forbids a refusal:\n{}",
                report.render()
            );
            eprintln!("skipping the read-only arm: probe refused");
            return;
        }
        SandboxProvision::Proven { spawn, report } => {
            assert!(report.proves_runner(), "{}", report.render());
            spawn
        }
    };
    let script = format!(
        "cat '{root}/seed.txt' || exit 10; '{root}/tool.sh' || exit 11; \
         if echo x > '{root}/new.txt'; then exit 12; fi; \
         if echo x >> '{root}/seed.txt'; then exit 13; fi; \
         if rm '{root}/seed.txt'; then exit 14; fi; \
         if mkdir '{root}/d'; then exit 15; fi; \
         echo ok > '{scratch}/w.txt' || exit 16",
        root = root.display(),
        scratch = scratch.display(),
    );
    let out = spawn
        .command(Path::new("/bin/sh"))
        .args(["-c", &script])
        .output()
        .expect("the confined shell runs");
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout {:?} stderr {:?}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("Permission denied") || stderr.contains("Read-only"),
        "a refused write says so: {stderr:?}"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("seed.txt")).unwrap(),
        "seed\n"
    );
    assert!(!root.join("new.txt").exists() && !root.join("d").exists());
    assert_eq!(
        std::fs::read_to_string(scratch.join("w.txt")).unwrap(),
        "ok\n"
    );
}

/// A denial strictly inside a writable root has no Landlock expression and is
/// still refused rather than widened.
#[test]
fn a_denial_inside_a_writable_root_is_refused_not_widened() {
    let temp = TempRoot::new("linux-inner-denial");
    let root = temp.path().join("checkout");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let sandbox = RunSandbox::new([root.clone()], std::iter::empty())
        .unwrap()
        .with_write_denied(root.join(".git"))
        .unwrap();
    let dirs = [PathBuf::from("/bin")];
    // Refused by the probe (the confinement cannot be built) or by the builder;
    // never a proven spawn that silently drops the denial.
    match sandbox.prepare_with_program_dirs(&dirs) {
        Err(_) | Ok(SandboxProvision::Refused(_)) => {}
        Ok(SandboxProvision::Proven { .. }) => panic!("the inner denial must not be widened"),
    }
}
