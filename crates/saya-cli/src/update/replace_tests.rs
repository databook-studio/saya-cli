use super::replace::replace;
use std::fs;

fn dir(name: &str) -> tempfile::TempDir {
    super::support::temp_dir(name)
}

#[test]
fn overwrite_strategy_swaps_contents_and_leaves_no_temp_files() {
    let guard = dir("overwrite");
    let dir = guard.path().to_path_buf();
    let target = dir.join("saya");
    fs::write(&target, b"old").unwrap();
    replace(&target, b"new", false).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"new");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o111,
            0o111
        );
    }
}

#[test]
fn rename_aside_strategy_keeps_the_old_file_beside_the_new_one() {
    let guard = dir("aside");
    let dir = guard.path().to_path_buf();
    let target = dir.join("saya.exe");
    fs::write(&target, b"old").unwrap();
    replace(&target, b"new", true).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"new");
    assert_eq!(fs::read(dir.join("saya.exe.old")).unwrap(), b"old");
    // A second update replaces the stale aside file instead of failing.
    replace(&target, b"newer", true).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"newer");
    assert_eq!(fs::read(dir.join("saya.exe.old")).unwrap(), b"new");
}

#[test]
fn a_failed_write_leaves_the_target_untouched() {
    let guard = dir("fail");
    let dir = guard.path().to_path_buf();
    let target = dir.join("missing-dir").join("saya");
    assert!(replace(&target, b"new", false).is_err());
    assert!(!target.exists());
}
