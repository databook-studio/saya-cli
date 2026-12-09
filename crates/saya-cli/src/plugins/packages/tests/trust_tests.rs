//! P3: trust is keyed by URL, commit and digest, and lives outside the repository.

use std::fs;
use std::path::Path;

use super::super::lock::Entry;
use super::super::trust::Trust;

const A: &str = "/projects/a";

fn project() -> &'static Path {
    Path::new(A)
}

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
    assert!(!Trust::new(state.path()).is_trusted(&entry(), project()));
}

#[test]
fn trust_persists_and_is_keyed_by_all_three_fields() {
    let state = tempfile::tempdir().unwrap();
    Trust::new(state.path()).trust(&entry(), project()).unwrap();
    let again = Trust::new(state.path());
    assert!(again.is_trusted(&entry(), project()));
    let mut other = entry();
    other.commit = "f".repeat(40);
    assert!(!again.is_trusted(&other, project()));
    let mut other = entry();
    other.digest = "b".repeat(64);
    assert!(!again.is_trusted(&other, project()));
    let mut other = entry();
    other.url = "https://example.com/team/other.git".into();
    assert!(!again.is_trusted(&other, project()));
    let mut renamed = entry();
    renamed.name = "different".into();
    assert!(
        !again.is_trusted(&renamed, project()),
        "the name is part of the key"
    );
}

#[test]
fn trusting_twice_adds_one_line_and_forget_removes_it() {
    let state = tempfile::tempdir().unwrap();
    let trust = Trust::new(state.path());
    trust.trust(&entry(), project()).unwrap();
    trust.trust(&entry(), project()).unwrap();
    let text = fs::read_to_string(state.path().join("trusted-packages")).unwrap();
    assert_eq!(text.lines().count(), 1);
    trust.forget(&entry(), project()).unwrap();
    assert!(!trust.is_trusted(&entry(), project()));
}

#[test]
fn a_field_that_would_break_the_line_is_refused() {
    let state = tempfile::tempdir().unwrap();
    let trust = Trust::new(state.path());
    let mut bad = entry();
    bad.url = "https://example.com/a b".into();
    assert!(trust.trust(&bad, project()).is_err());
    let mut bad = entry();
    bad.url = "https://example.com/a\nb".into();
    assert!(trust.trust(&bad, project()).is_err());
    assert!(!trust.is_trusted(&bad, project()));
}

#[test]
fn a_garbled_or_oversize_trust_file_trusts_nothing_extra() {
    let state = tempfile::tempdir().unwrap();
    let path = state.path().join("trusted-packages");
    fs::write(&path, "garbage\n\n   \nonly two\n").unwrap();
    assert!(!Trust::new(state.path()).is_trusted(&entry(), project()));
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
        !Trust::new(state.path()).is_trusted(&entry(), project()),
        "past the cap, nothing is read"
    );
}

#[test]
fn trust_given_in_one_project_does_not_carry_to_another() {
    let state = tempfile::tempdir().unwrap();
    let trust = Trust::new(state.path());
    trust.trust(&entry(), Path::new("/projects/a")).unwrap();
    assert!(trust.is_trusted(&entry(), Path::new("/projects/a")));
    assert!(!trust.is_trusted(&entry(), Path::new("/projects/b")));
    trust.forget(&entry(), Path::new("/projects/b")).unwrap();
    assert!(
        trust.is_trusted(&entry(), Path::new("/projects/a")),
        "forgetting elsewhere keeps it"
    );
}

#[test]
fn a_rename_asks_again() {
    let state = tempfile::tempdir().unwrap();
    let trust = Trust::new(state.path());
    trust.trust(&entry(), project()).unwrap();
    let mut renamed = entry();
    renamed.name = "different".into();
    assert!(!trust.is_trusted(&renamed, project()));
}

#[test]
fn two_spellings_of_one_folder_are_one_project() {
    let state = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    fs::create_dir(work.path().join("sub")).unwrap();
    let trust = Trust::new(state.path());
    trust.trust(&entry(), work.path()).unwrap();
    assert!(trust.is_trusted(&entry(), &work.path().join("sub").join("..")));
    assert!(!trust.is_trusted(&entry(), &work.path().join("sub")));
}

#[test]
fn a_line_in_the_old_three_field_form_trusts_nothing() {
    let state = tempfile::tempdir().unwrap();
    let e = entry();
    fs::write(
        state.path().join("trusted-packages"),
        format!("{} {} {}\n", e.commit, e.digest, e.url),
    )
    .unwrap();
    assert!(!Trust::new(state.path()).is_trusted(&e, project()));
}
