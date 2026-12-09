//! P4: installed packages as the third source of skills.

use std::fs;
use std::path::Path;

use serde_json::json;

use super::super::listing::context_block;
use super::super::{MAX_SKILLS, SkillSource, Skills, list_text, plugin};
use super::fixtures::{Folders, text};
use crate::plugins::packages::provided::{PackageSet, Provided};

/// A package folder holding the given skills, as the store would.
fn package(root: &Path, origin: &str, project: bool, skills: &[(&str, &str)]) -> Provided {
    let dir = root.join(origin.replace(['@', ' ', '(', ')'], "_"));
    for (name, description) in skills {
        let folder = dir.join("skills").join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("SKILL.md"),
            text(name, description, "PACKAGE-BODY"),
        )
        .unwrap();
    }
    Provided {
        origin: origin.into(),
        project,
        commands_dir: dir.join("commands"),
        skills_dir: dir.join("skills"),
    }
}

fn set(provided: Vec<Provided>) -> PackageSet {
    PackageSet {
        provided,
        notices: Vec::new(),
    }
}

fn load(folders: &Folders, packages: &PackageSet) -> Skills {
    Skills::load_with(folders.config.path(), Some(folders.work.path()), packages)
}

#[test]
fn package_skills_come_after_user_and_project_with_a_package_label() {
    let folders = Folders::new();
    folders.user("mine", &text("mine", "User skill", "b"));
    folders.project("theirs", &text("theirs", "Project skill", "b"));
    let store = tempfile::tempdir().unwrap();
    let pkg = package(
        store.path(),
        "team@0123456",
        false,
        &[("review", "Package skill")],
    );
    let skills = load(&folders, &set(vec![pkg]));
    let names: Vec<&str> = skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["mine", "theirs", "review"]);
    let review = skills.get("review").unwrap();
    assert_eq!(review.source, SkillSource::Package);
    assert_eq!(review.label(), "package team@0123456");
    let listing = list_text(&skills);
    assert!(listing.contains("package team@0123456"), "{listing}");
    let block = context_block(&skills).unwrap();
    assert!(
        block.body.contains("- review: Package skill"),
        "{}",
        block.body
    );
}

#[test]
fn a_package_never_displaces_a_user_or_project_skill() {
    let folders = Folders::new();
    folders.user("same", &text("same", "Mine", "b"));
    folders.project("also", &text("also", "Repo", "b"));
    let store = tempfile::tempdir().unwrap();
    let pkg = package(
        store.path(),
        "team@0123456",
        false,
        &[("same", "Theirs"), ("also", "Theirs")],
    );
    let skills = load(&folders, &set(vec![pkg]));
    assert_eq!(skills.get("same").unwrap().description, "Mine");
    assert_eq!(skills.get("also").unwrap().description, "Repo");
    let notes: Vec<&String> = skills.notices().collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("package team@0123456") && n.contains("user's skill")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("package team@0123456") && n.contains("project's skill")),
        "{notes:?}"
    );
}

#[test]
fn between_two_packages_the_first_wins_and_the_second_says_so() {
    let folders = Folders::new();
    let store = tempfile::tempdir().unwrap();
    let first = package(store.path(), "one@1111111", false, &[("dup", "First")]);
    let second = package(store.path(), "two@2222222", false, &[("dup", "Second")]);
    let skills = load(&folders, &set(vec![first, second]));
    assert_eq!(skills.get("dup").unwrap().description, "First");
    let notes: Vec<&String> = skills.notices().collect();
    assert_eq!(notes.len(), 1);
    assert!(
        notes[0].contains("two@2222222") && notes[0].contains("package one@1111111"),
        "{notes:?}"
    );
}

#[test]
fn the_global_skill_cap_is_shared_with_packages() {
    let folders = Folders::new();
    for n in 0..MAX_SKILLS - 1 {
        let name = format!("user-{n:02}");
        folders.user(&name, &text(&name, "d", "b"));
    }
    let store = tempfile::tempdir().unwrap();
    let pkg = package(
        store.path(),
        "team@0123456",
        false,
        &[("extra-a", "d"), ("extra-b", "d")],
    );
    let skills = load(&folders, &set(vec![pkg]));
    assert_eq!(skills.iter().count(), MAX_SKILLS);
    assert!(skills.get("extra-a").is_some() && skills.get("extra-b").is_none());
    assert!(
        skills.notices().any(|n| n.contains("at most")),
        "{:?}",
        skills.notices().collect::<Vec<_>>()
    );
}

#[test]
fn a_symlinked_skill_folder_in_a_package_is_refused() {
    let folders = Folders::new();
    let store = tempfile::tempdir().unwrap();
    let pkg = package(store.path(), "team@0123456", false, &[("real", "d")]);
    let outside = store.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("SKILL.md"), text("linked", "d", "b")).unwrap();
    std::os::unix::fs::symlink(&outside, pkg.skills_dir.join("linked")).unwrap();
    let skills = load(&folders, &set(vec![pkg]));
    assert!(skills.get("linked").is_none());
    assert!(skills.get("real").is_some());
    assert!(skills.notices().any(|n| n.contains("symlink")));
}

#[test]
fn resolver_notices_are_kept_and_counted() {
    let folders = Folders::new();
    let packages = PackageSet {
        provided: Vec::new(),
        notices: vec!["package x: skipped, the project package is not trusted".into()],
    };
    let skills = load(&folders, &packages);
    assert_eq!(skills.notices().count(), 1);
    assert!(skills.startup_note().is_some());
    assert!(list_text(&skills).contains("not trusted"));
}

#[test]
fn with_no_package_the_bytes_are_exactly_what_they_were() {
    let folders = Folders::new();
    folders.user("review", &text("review", "Review a diff", "b"));
    folders.project("deploy", &text("deploy", "Ship it", "b"));
    let plain = folders.load();
    let empty = load(&folders, &PackageSet::default());
    assert_eq!(plain, empty);
    let block = context_block(&empty).unwrap();
    assert_eq!(
        block.body,
        "Skills you can load. Call the `skill` tool with a name to read that skill's \
         instructions before you use it.\n- review: Review a diff\n- deploy: Ship it"
    );
    let width = "review".len();
    assert_eq!(
        list_text(&empty),
        format!(
            "Skills (2):\n  {:<width$}  user     Review a diff\n  {:<width$}  project  Ship it\n\n\
             Project skills come from the repository: text for the model that grants no permission.",
            "review", "deploy"
        )
        .replace("user     ", "user     ")
    );
    // An installed package with no skills adds nothing to either.
    let store = tempfile::tempdir().unwrap();
    let bare = package(store.path(), "team@0123456", false, &[]);
    let with_bare = load(&folders, &set(vec![bare]));
    assert_eq!(context_block(&with_bare).unwrap().body, block.body);
    assert_eq!(list_text(&with_bare), list_text(&empty));
}

#[tokio::test]
async fn a_user_package_skill_is_trusted_text_and_a_project_one_is_not() {
    let folders = Folders::new();
    let store = tempfile::tempdir().unwrap();
    let user = package(store.path(), "team@0123456", false, &[("u-skill", "d")]);
    let project = package(
        store.path(),
        "repo@abcdef0 (project)",
        true,
        &[("p-skill", "d")],
    );
    let skills = std::sync::Arc::new(load(&folders, &set(vec![user, project])));
    let executor = plugin(&skills).expect("a plugin").executor().unwrap();
    let trusted = executor
        .execute("skill", json!({"name": "u-skill"}))
        .await
        .unwrap();
    let text = trusted["provenance"].as_str().unwrap();
    assert!(
        text.contains("package team@0123456") && text.contains("grants no permission"),
        "{text}"
    );
    assert!(!text.contains("untrusted"), "{text}");
    assert_eq!(trusted["source"], "package");
    let untrusted = executor
        .execute("skill", json!({"name": "p-skill"}))
        .await
        .unwrap();
    let text = untrusted["provenance"].as_str().unwrap();
    assert!(
        text.contains("untrusted") && text.contains("repo@abcdef0"),
        "{text}"
    );
    assert!(list_text(&skills).contains("Project skills come from the repository"));
}

#[test]
fn a_session_with_only_package_skills_has_the_plugin() {
    let folders = Folders::new();
    assert!(plugin(&std::sync::Arc::new(load(&folders, &PackageSet::default()))).is_none());
    let store = tempfile::tempdir().unwrap();
    let pkg = package(store.path(), "team@0123456", false, &[("review", "d")]);
    assert!(plugin(&std::sync::Arc::new(load(&folders, &set(vec![pkg])))).is_some());
}

#[test]
fn rebasing_keeps_user_scope_packages_and_drops_project_scope_ones() {
    let folders = Folders::new();
    let store = tempfile::tempdir().unwrap();
    let user = package(store.path(), "team@0123456", false, &[("u-skill", "d")]);
    let project = package(
        store.path(),
        "repo@abcdef0 (project)",
        true,
        &[("p-skill", "d")],
    );
    let skills = load(&folders, &set(vec![user, project]));
    let elsewhere = tempfile::tempdir().unwrap();
    let rebased = skills.rebased(Some(elsewhere.path()));
    assert!(rebased.get("u-skill").is_some());
    assert!(rebased.get("p-skill").is_none());
}
