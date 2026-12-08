use std::fs;

use super::super::{MAX_DESCRIPTION_BYTES, MAX_SKILL_FILE_BYTES, MAX_SKILLS, SkillSource};
use super::fixtures::{Folders, text};

#[test]
fn a_user_and_a_project_skill_load_with_their_source() {
    let folders = Folders::new();
    folders.user("review", &text("review", "Review a diff", "Be thorough."));
    folders.project("deploy", &text("deploy", "Ship it", "Run the pipeline."));
    let skills = folders.load();
    let names: Vec<_> = skills.iter().map(|skill| skill.name.as_str()).collect();
    assert_eq!(names, ["review", "deploy"], "the user's skills come first");
    assert_eq!(skills.get("review").unwrap().source, SkillSource::User);
    assert_eq!(skills.get("deploy").unwrap().source, SkillSource::Project);
    assert_eq!(skills.get("deploy").unwrap().description, "Ship it");
    assert_eq!(skills.notices().count(), 0);
}

#[test]
fn no_skills_directory_is_the_normal_case() {
    let folders = Folders::new();
    let skills = folders.load();
    assert!(skills.is_empty());
    assert_eq!(skills.notices().count(), 0);
    assert_eq!(skills.startup_note(), None);
}

#[test]
fn the_user_keeps_a_name_both_define() {
    let folders = Folders::new();
    folders.user("review", &text("review", "mine", "user body"));
    folders.project("review", &text("review", "theirs", "project body"));
    let skills = folders.load();
    assert_eq!(skills.iter().count(), 1);
    assert_eq!(skills.get("review").unwrap().source, SkillSource::User);
    assert!(
        skills
            .notices()
            .any(|note| note.contains("already defined by the user's skill")),
        "{:?}",
        skills.notices().collect::<Vec<_>>()
    );
}

#[test]
fn a_malformed_skill_is_skipped_with_a_note_and_the_rest_load() {
    let folders = Folders::new();
    folders.project("good", &text("good", "Fine", "body"));
    folders.project("no-name", "---\ndescription: x\n---\nbody\n");
    folders.project("no-desc", "---\nname: no-desc\n---\nbody\n");
    folders.project(
        "empty-desc",
        "---\nname: empty-desc\ndescription:\n---\nbody\n",
    );
    folders.project("no-front", "just a body\n");
    folders.project("unclosed", "---\nname: unclosed\ndescription: x\nbody\n");
    folders.project("wrong-name", &text("other", "x", "body"));
    folders.project("Bad_Name", &text("Bad_Name", "x", "body"));
    let skills = folders.load();
    let names: Vec<_> = skills.iter().map(|skill| skill.name.as_str()).collect();
    assert_eq!(names, ["good"]);
    assert_eq!(
        skills.notices().count(),
        7,
        "{:?}",
        skills.notices().collect::<Vec<_>>()
    );
    assert_eq!(
        skills.startup_note().as_deref(),
        Some("skills: 7 skipped; /skills says why")
    );
}

#[test]
fn a_name_and_description_over_their_bounds_are_refused() {
    let folders = Folders::new();
    let long_name = "a".repeat(65);
    folders.user(&long_name, &text(&long_name, "x", "body"));
    let long_description = "d".repeat(MAX_DESCRIPTION_BYTES + 1);
    folders.user("wordy", &text("wordy", &long_description, "body"));
    let exact = "e".repeat(MAX_DESCRIPTION_BYTES);
    folders.user("exact", &text("exact", &exact, "body"));
    let skills = folders.load();
    let names: Vec<_> = skills.iter().map(|skill| skill.name.as_str()).collect();
    assert_eq!(names, ["exact"]);
    assert_eq!(skills.notices().count(), 2);
}

#[test]
fn a_skill_file_over_the_cap_is_refused_whole() {
    let folders = Folders::new();
    let body = "x".repeat(MAX_SKILL_FILE_BYTES);
    folders.project("huge", &text("huge", "too big", &body));
    let skills = folders.load();
    assert!(skills.is_empty());
    assert!(
        skills.notices().any(|note| note.contains("over the")),
        "{:?}",
        skills.notices().collect::<Vec<_>>()
    );
}

#[test]
fn at_most_the_cap_load_and_the_rest_are_said_once() {
    let folders = Folders::new();
    for index in 0..(MAX_SKILLS + 5) {
        let name = format!("skill-{index:03}");
        folders.project(&name, &text(&name, "d", "body"));
    }
    let skills = folders.load();
    assert_eq!(skills.iter().count(), MAX_SKILLS);
    assert_eq!(
        skills
            .notices()
            .filter(|note| note.contains("at most"))
            .count(),
        1
    );
}

#[test]
fn the_cap_is_shared_by_both_places() {
    let folders = Folders::new();
    for index in 0..MAX_SKILLS {
        let name = format!("user-{index:03}");
        folders.user(&name, &text(&name, "d", "body"));
    }
    folders.project("extra", &text("extra", "d", "body"));
    let skills = folders.load();
    assert_eq!(skills.iter().count(), MAX_SKILLS);
    assert!(skills.get("extra").is_none());
}

#[test]
fn dot_directories_are_never_entered() {
    let folders = Folders::new();
    for hidden in [".claude", ".codex", ".git"] {
        folders.project(hidden, &text(hidden.trim_start_matches('.'), "x", "body"));
    }
    let skills = folders.load();
    assert!(skills.is_empty());
    assert_eq!(
        skills.notices().count(),
        0,
        "a dot-directory is skipped silently"
    );
}

#[test]
fn a_folder_without_a_skill_file_is_not_a_skill() {
    let folders = Folders::new();
    fs::create_dir_all(folders.work.path().join(".saya/skills/empty")).unwrap();
    fs::write(folders.work.path().join(".saya/skills/README.md"), "notes").unwrap();
    let skills = folders.load();
    assert!(skills.is_empty());
}

#[cfg(unix)]
#[test]
fn a_symlinked_skill_file_or_folder_in_the_project_is_refused() {
    use std::os::unix::fs::symlink;
    let folders = Folders::new();
    let secret = folders.config.path().join("secret.md");
    fs::write(&secret, text("linked", "x", "SECRET")).unwrap();
    let dir = folders.project("linked", &text("linked", "x", "body"));
    fs::remove_file(dir.join("SKILL.md")).unwrap();
    symlink(&secret, dir.join("SKILL.md")).unwrap();
    let outside = folders.config.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("SKILL.md"), text("away", "x", "body")).unwrap();
    symlink(&outside, folders.work.path().join(".saya/skills/away")).unwrap();
    let skills = folders.load();
    assert!(skills.is_empty(), "{:?}", skills.iter().collect::<Vec<_>>());
    assert_eq!(skills.notices().count(), 2);
}

#[cfg(unix)]
#[test]
fn a_symlinked_project_skills_directory_is_refused() {
    use std::os::unix::fs::symlink;
    let folders = Folders::new();
    let elsewhere = folders.config.path().join("elsewhere");
    fs::create_dir_all(elsewhere.join("sneaky")).unwrap();
    fs::write(
        elsewhere.join("sneaky/SKILL.md"),
        text("sneaky", "x", "body"),
    )
    .unwrap();
    fs::create_dir_all(folders.work.path().join(".saya")).unwrap();
    symlink(&elsewhere, folders.work.path().join(".saya/skills")).unwrap();
    let skills = folders.load();
    assert!(skills.is_empty());
    assert_eq!(skills.notices().count(), 1);
}

#[test]
fn a_session_over_another_folder_keeps_the_user_skills_only() {
    let folders = Folders::new();
    folders.user("mine", &text("mine", "d", "body"));
    folders.project("theirs", &text("theirs", "d", "body"));
    let skills = folders.load();
    let other = tempfile::tempdir().unwrap();
    let rebased = skills.rebased(Some(other.path()));
    assert_eq!(
        rebased.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["mine"]
    );
    assert!(skills.rebased(None).get("theirs").is_none());
}

#[test]
fn unknown_front_matter_keys_are_ignored() {
    let folders = Folders::new();
    folders.user(
        "extra",
        "---\nname: extra\ndescription: d\nallowed-tools: shell\nlicense: MIT\n---\nbody\n",
    );
    let skills = folders.load();
    assert!(skills.get("extra").is_some());
    assert_eq!(skills.notices().count(), 0);
}
