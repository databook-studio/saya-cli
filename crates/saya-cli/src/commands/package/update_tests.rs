//! `saya package update` over a temporary home and a local repository.

use super::tests::{Home, PUBLIC, add, repo};
use crate::cli::PackageCommand;
use crate::plugins::packages::lock::Lock;
use crate::plugins::packages::test_support::Repo;

fn update(name: Option<&str>, yes: bool) -> PackageCommand {
    PackageCommand::Update {
        name: name.map(str::to_owned),
        project: false,
        yes,
    }
}

fn moved_repo(home: &Home) -> (Repo, String, String) {
    let (repo, old) = repo();
    home.serve(&repo);
    home.run(add(PUBLIC, false, true), None);
    repo.write("commands/second.md", "---\ndescription: d\n---\nbody\n");
    let new = repo.commit();
    (repo, old, new)
}

fn pinned_commit(home: &Home) -> String {
    Lock::read(&home.roots().user_lock()).unwrap().entries[0]
        .commit
        .clone()
}

#[test]
fn update_shows_the_change_asks_and_re_pins() {
    let home = Home::new();
    let (_repo, old, new) = moved_repo(&home);
    let (code, out, err, asked) = home.run(update(Some("team-prompts"), false), Some(true));
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(asked.len(), 1);
    for needle in [&old[..7], new.as_str(), "+ commands/second.md", "1 added"] {
        assert!(asked[0].contains(needle), "{needle} in {}", asked[0]);
    }
    assert!(out.contains("Updated team-prompts to"), "{out}");
    assert_eq!(pinned_commit(&home), new);
}

#[test]
fn update_declined_or_unattended_keeps_the_old_pin() {
    let home = Home::new();
    let (_repo, old, _new) = moved_repo(&home);
    let (code, ..) = home.run(update(None, false), Some(false));
    assert_eq!(code, 1);
    let (code, out, err, _) = home.run(update(None, false), None);
    assert_eq!(code, 1);
    assert!(format!("{out}{err}").contains("--yes"), "{out}{err}");
    assert_eq!(pinned_commit(&home), old);
}

#[test]
fn update_with_yes_and_an_unchanged_ref() {
    let home = Home::new();
    let (_repo, _old, new) = moved_repo(&home);
    let (code, out, ..) = home.run(update(None, true), None);
    assert_eq!(code, 0, "{out}");
    assert_eq!(pinned_commit(&home), new);
    let (code, out, ..) = home.run(update(None, true), None);
    assert_eq!(code, 0);
    assert!(out.contains("up to date"), "{out}");
}

#[test]
fn an_update_that_breaks_the_rules_is_reported_and_changes_nothing() {
    let home = Home::new();
    let (repo, old, _new) = moved_repo(&home);
    repo.write("skills/review/run.sh", "echo");
    repo.commit();
    let (code, out, err, _) = home.run(update(Some("team-prompts"), true), None);
    assert_eq!(code, 1);
    assert!(format!("{out}{err}").contains("run.sh"), "{out}{err}");
    assert_eq!(pinned_commit(&home), old);
}

#[test]
fn update_with_nothing_installed() {
    let home = Home::new();
    let (code, out, ..) = home.run(update(None, true), None);
    assert_eq!((code, out.trim()), (0, "No packages to update."));
}
