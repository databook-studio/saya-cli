//! P4: what a session hands the loaders.

use super::super::lock::Lock;
use super::super::provided::PackageSet;
use super::super::registry::{Roots, project_lock};
use super::super::session::{Session, session_over};
use super::super::store::Store;
use super::super::tree::validate;
use super::fixtures::{SAYA, good};

fn roots() -> (tempfile::TempDir, tempfile::TempDir, Roots) {
    let (config, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let roots = Roots {
        config_home: config.path().into(),
        state_dir: state.path().into(),
    };
    (config, state, roots)
}

fn entry(digest: &str, name: &str) -> super::super::lock::Entry {
    super::super::lock::Entry {
        name: name.into(),
        url: "https://example.com/team/prompts.git".into(),
        reference: None,
        commit: "0123456789abcdef0123456789abcdef01234567".into(),
        digest: digest.into(),
    }
}

#[test]
fn no_package_installed_is_the_default_session() {
    let (_config, _state, roots) = roots();
    let work = tempfile::tempdir().unwrap();
    assert_eq!(
        session_over(&roots, Some(work.path()), true),
        Session::default()
    );
    assert_eq!(session_over(&roots, None, false).set, PackageSet::default());
}

#[test]
fn an_installed_package_is_named_by_name_and_short_commit() {
    let (_config, state, roots) = roots();
    let package = validate(good(), SAYA).unwrap();
    Store::new(state.path()).install(&package).unwrap();
    let mut lock = Lock::default();
    lock.put(entry(&package.digest, "team-prompts"));
    lock.write(&roots.user_lock()).unwrap();
    let session = session_over(&roots, None, false);
    let provided = &session.set.provided[0];
    assert_eq!(provided.origin, "team-prompts@0123456");
    assert!(!provided.project);
    assert!(provided.commands_dir.ends_with("commands") && provided.skills_dir.ends_with("skills"));
}

#[test]
fn a_project_package_is_marked_and_waits_unless_headless() {
    let (_config, state, roots) = roots();
    let work = tempfile::tempdir().unwrap();
    let package = validate(good(), SAYA).unwrap();
    Store::new(state.path()).install(&package).unwrap();
    let mut lock = Lock::default();
    lock.put(entry(&package.digest, "team-prompts"));
    lock.write(&project_lock(work.path())).unwrap();
    let asked = session_over(&roots, Some(work.path()), true);
    assert!(asked.set.provided.is_empty());
    assert_eq!(asked.pending.len(), 1);
    let headless = session_over(&roots, Some(work.path()), false);
    assert!(headless.pending.is_empty() && headless.set.provided.is_empty());
    assert_eq!(headless.set.notices.len(), 1);
}
