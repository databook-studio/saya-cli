//! P3: the lock round-trips and refuses anything that is not plain data.

use std::fs;

use super::super::lock::{Entry, Lock};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn entry(name: &str) -> Entry {
    Entry {
        name: name.into(),
        url: "https://example.com/team/prompts.git".into(),
        reference: Some("v1".into()),
        commit: COMMIT.into(),
        digest: "a".repeat(64),
    }
}

fn read_text(text: &str) -> Result<Lock, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("packages.toml");
    fs::write(&path, text).unwrap();
    Lock::read(&path).map_err(|e| e.to_string())
}

#[test]
fn a_lock_round_trips_sorted_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/packages.toml");
    let mut lock = Lock::default();
    lock.put(entry("zeta"));
    lock.put(entry("alpha"));
    let mut bare = entry("middle");
    bare.reference = None;
    lock.put(bare.clone());
    lock.write(&path).unwrap();
    let read = Lock::read(&path).unwrap();
    let names: Vec<&str> = read.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["alpha", "middle", "zeta"]);
    assert_eq!(read.get("middle"), Some(&bare));
    assert_eq!(read.get("alpha").unwrap().reference.as_deref(), Some("v1"));
    let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap()).unwrap().collect();
    assert_eq!(leftovers.len(), 1, "no temporary file stays behind");
}

#[test]
fn put_replaces_by_name_and_remove_returns_the_entry() {
    let mut lock = Lock::default();
    lock.put(entry("a"));
    let mut newer = entry("a");
    newer.commit = "f".repeat(40);
    lock.put(newer.clone());
    assert_eq!(lock.entries, [newer.clone()]);
    assert_eq!(lock.remove("a"), Some(newer));
    assert_eq!(lock.remove("a"), None);
}

#[test]
fn a_missing_lock_is_an_empty_one() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        Lock::read(&dir.path().join("absent.toml")).unwrap(),
        Lock::default()
    );
}

#[test]
fn unknown_keys_and_malformed_entries_are_refused() {
    let ok = format!(
        "[[package]]\nname = \"a\"\nurl = \"https://example.com/a/b\"\ncommit = \"{COMMIT}\"\ndigest = \"{}\"\n",
        "a".repeat(64)
    );
    assert!(read_text(&ok).is_ok());
    let cases = [
        format!("{ok}hook = \"x\"\n"),
        ok.replace("name = \"a\"", "name = \"Bad Name\""),
        ok.replace("https://example.com/a/b", "http://example.com/a/b"),
        ok.replace("https://example.com/a/b", "file:///etc"),
        ok.replace(COMMIT, "main"),
        ok.replace(&"a".repeat(64), "../escape"),
        format!("{ok}ref = \"--upload-pack=x\"\n"),
        format!("{ok}ref = \"{}\"\n", "r".repeat(200)),
        format!("{ok}\n{ok}"),
        "[[package]]\nname = \"a\"\n".into(),
        "version = 1\n".into(),
        "not toml {{".into(),
    ];
    for text in cases {
        assert!(read_text(&text).is_err(), "{text}");
    }
}

#[test]
fn too_many_entries_and_oversize_files_are_refused() {
    let mut text = String::new();
    for n in 0..33 {
        text.push_str(&format!("[[package]]\nname = \"p{n}\"\nurl = \"https://example.com/a/b\"\ncommit = \"{COMMIT}\"\ndigest = \"{}\"\n", "a".repeat(64)));
    }
    assert!(read_text(&text).is_err());
    assert!(read_text(&"#".repeat(70_000)).is_err());
}

#[cfg(unix)]
#[test]
fn a_symlinked_lock_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real.toml");
    fs::write(&real, "").unwrap();
    let link = dir.path().join("packages.toml");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(Lock::read(&link).is_err());
}
