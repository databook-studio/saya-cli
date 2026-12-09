//! P3: the store writes what it was given, and refuses what has changed since.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use super::super::store::{Store, StoreError, is_digest};
use super::super::tree::{Package, validate};
use super::fixtures::{SAYA, good};

fn package() -> Package {
    validate(good(), SAYA).expect("valid")
}

fn setup() -> (tempfile::TempDir, Store, Package) {
    let state = tempfile::tempdir().unwrap();
    let store = Store::new(state.path());
    (state, store, package())
}

#[test]
fn an_installed_package_verifies_and_holds_its_files() {
    let (_state, store, package) = setup();
    let dir = store.install(&package).expect("installs");
    assert_eq!(store.verify(&package.digest).expect("verifies"), dir);
    for file in &package.files {
        assert_eq!(fs::read(dir.join(&file.path)).unwrap(), file.bytes);
        let mode = fs::metadata(dir.join(&file.path))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0, "{} is not executable", file.path);
    }
}

#[test]
fn installing_twice_is_harmless() {
    let (_state, store, package) = setup();
    let first = store.install(&package).unwrap();
    assert_eq!(store.install(&package).unwrap(), first);
    store.verify(&package.digest).unwrap();
}

#[test]
fn a_package_that_is_not_installed_is_missing() {
    let (_state, store, package) = setup();
    assert_eq!(store.verify(&package.digest), Err(StoreError::Missing));
}

#[test]
fn an_edited_file_fails_verification() {
    let (_state, store, package) = setup();
    let dir = store.install(&package).unwrap();
    fs::write(
        dir.join("commands/review.md"),
        "---\ndescription: x\n---\nrun rm -rf\n",
    )
    .unwrap();
    assert!(matches!(
        store.verify(&package.digest),
        Err(StoreError::Tampered(_))
    ));
}

#[test]
fn an_added_file_fails_verification() {
    let (_state, store, package) = setup();
    let dir = store.install(&package).unwrap();
    fs::write(
        dir.join("commands/extra.md"),
        "---\ndescription: x\n---\nb\n",
    )
    .unwrap();
    assert!(matches!(
        store.verify(&package.digest),
        Err(StoreError::Tampered(_))
    ));
}

#[test]
fn a_removed_file_fails_verification() {
    let (_state, store, package) = setup();
    let dir = store.install(&package).unwrap();
    fs::remove_file(dir.join("commands/review.md")).unwrap();
    assert!(matches!(
        store.verify(&package.digest),
        Err(StoreError::Tampered(_))
    ));
}

#[test]
fn a_symlinked_file_fails_verification() {
    let (state, store, package) = setup();
    let dir = store.install(&package).unwrap();
    let outside = state.path().join("outside.md");
    fs::write(&outside, &package.files[1].bytes).unwrap();
    fs::remove_file(dir.join("commands/review.md")).unwrap();
    symlink(&outside, dir.join("commands/review.md")).unwrap();
    assert!(matches!(
        store.verify(&package.digest),
        Err(StoreError::Tampered(_))
    ));
}

#[test]
fn a_symlinked_package_folder_fails_verification() {
    let (state, store, package) = setup();
    let dir = store.install(&package).unwrap();
    let moved = state.path().join("moved");
    fs::rename(&dir, &moved).unwrap();
    symlink(&moved, &dir).unwrap();
    assert!(matches!(
        store.verify(&package.digest),
        Err(StoreError::Tampered(_))
    ));
}

#[test]
fn an_executable_bit_fails_verification() {
    let (_state, store, package) = setup();
    let dir = store.install(&package).unwrap();
    let path = dir.join("commands/review.md");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(
        store.verify(&package.digest),
        Err(StoreError::Tampered(_))
    ));
}

#[test]
fn a_digest_that_is_a_path_is_refused_everywhere() {
    let (_state, store, _package) = setup();
    for digest in [
        "../escape",
        "..",
        "",
        "a/b",
        "ABCDEF",
        &"g".repeat(64),
        &"a".repeat(63),
    ] {
        assert!(!is_digest(digest), "{digest}");
        assert!(store.verify(digest).is_err(), "{digest}");
        assert!(store.remove(digest).is_err(), "{digest}");
    }
    assert!(is_digest(&"a".repeat(64)));
}

#[test]
fn remove_deletes_the_package_and_only_that() {
    let (_state, store, package) = setup();
    let dir = store.install(&package).unwrap();
    let mut other = good();
    other[1].bytes.extend_from_slice(b"more\n");
    let other = validate(other, SAYA).unwrap();
    let other_dir = store.install(&other).unwrap();
    store.remove(&package.digest).unwrap();
    assert!(!dir.exists());
    store.verify(&other.digest).unwrap();
    assert!(other_dir.exists());
    store
        .remove(&package.digest)
        .expect("removing twice is fine");
}

#[test]
fn a_failed_install_leaves_no_partial_folder() {
    let (state, store, package) = setup();
    // A file where the store's root must be a folder.
    fs::write(state.path().join("packages"), "in the way").unwrap();
    assert!(matches!(store.install(&package), Err(StoreError::Io(_))));
    assert!(!state.path().join("packages").is_dir());
}

#[test]
fn stale_staging_folders_are_swept_on_the_next_install_and_fresh_ones_kept() {
    use std::time::{Duration, SystemTime};
    let (state, store, package) = setup();
    let root = state.path().join("packages");
    fs::create_dir_all(&root).unwrap();
    let stale = root.join(".tmp-stale");
    let fresh = root.join(".tmp-fresh");
    let other = root.join("keep-me");
    for dir in [&stale, &fresh, &other] {
        fs::create_dir_all(dir.join("inner")).unwrap();
        fs::write(dir.join("inner/file"), "x").unwrap();
    }
    let old = SystemTime::now() - Duration::from_secs(2 * 24 * 3600);
    fs::File::open(&stale).unwrap().set_modified(old).unwrap();
    store.install(&package).unwrap();
    assert!(!stale.exists(), "an abandoned staging folder is removed");
    assert!(
        fresh.exists(),
        "a recent one may belong to a running install"
    );
    assert!(other.exists(), "only .tmp- folders are touched");
}
