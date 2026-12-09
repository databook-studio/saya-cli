//! P3: trust is keyed by URL, commit and digest, and lives outside the repository.

use std::fs;

use super::super::lock::Entry;
use super::super::trust::Trust;

fn entry() -> Entry {
    Entry {
        name: "a".into(),
        url: "https://example.com/team/prompts.git".into(),
        reference: None,
        commit: "0123456789abcdef0123456789abcdef01234567".into(),
        digest: "a".repeat(64),
    }
}

#[test]
fn nothing_is_trusted_until_the_user_says_so() {
    let state = tempfile::tempdir().unwrap();
    assert!(!Trust::new(state.path()).is_trusted(&entry()));
}

#[test]
fn trust_persists_and_is_keyed_by_all_three_fields() {
    let state = tempfile::tempdir().unwrap();
    Trust::new(state.path()).trust(&entry()).unwrap();
    let again = Trust::new(state.path());
    assert!(again.is_trusted(&entry()));
    let mut other = entry();
    other.commit = "f".repeat(40);
    assert!(!again.is_trusted(&other));
    let mut other = entry();
    other.digest = "b".repeat(64);
    assert!(!again.is_trusted(&other));
    let mut other = entry();
    other.url = "https://example.com/team/other.git".into();
    assert!(!again.is_trusted(&other));
    let mut renamed = entry();
    renamed.name = "different".into();
    assert!(
        again.is_trusted(&renamed),
        "the name is not part of the key"
    );
}

#[test]
fn trusting_twice_adds_one_line_and_forget_removes_it() {
    let state = tempfile::tempdir().unwrap();
    let trust = Trust::new(state.path());
    trust.trust(&entry()).unwrap();
    trust.trust(&entry()).unwrap();
    let text = fs::read_to_string(state.path().join("trusted-packages")).unwrap();
    assert_eq!(text.lines().count(), 1);
    trust.forget(&entry()).unwrap();
    assert!(!trust.is_trusted(&entry()));
}

#[test]
fn a_field_that_would_break_the_line_is_refused() {
    let state = tempfile::tempdir().unwrap();
    let trust = Trust::new(state.path());
    let mut bad = entry();
    bad.url = "https://example.com/a b".into();
    assert!(trust.trust(&bad).is_err());
    let mut bad = entry();
    bad.url = "https://example.com/a\nb".into();
    assert!(trust.trust(&bad).is_err());
    assert!(!trust.is_trusted(&bad));
}

#[test]
fn a_garbled_or_oversize_trust_file_trusts_nothing_extra() {
    let state = tempfile::tempdir().unwrap();
    let path = state.path().join("trusted-packages");
    fs::write(&path, "garbage\n\n   \nonly two\n").unwrap();
    assert!(!Trust::new(state.path()).is_trusted(&entry()));
    let mut text = "x".repeat(70_000);
    text.push('\n');
    text.push_str(&format!(
        "{} {} {}\n",
        entry().commit,
        entry().digest,
        entry().url
    ));
    fs::write(&path, text).unwrap();
    assert!(
        !Trust::new(state.path()).is_trusted(&entry()),
        "past the cap, nothing is read"
    );
}
