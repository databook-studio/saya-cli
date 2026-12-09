//! The directory adapter: bounds, malformed files, privacy, and the project
//! rules end to end over real files.

use super::merge_into;
use saya_config::{AgentFileSource, HelperAgents, MAX_AGENT_FILE_BYTES};
use std::fs;

fn write(dir: &std::path::Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn no_agent_directories_change_nothing() {
    let (user, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut agents = HelperAgents::builtin();
    let notes = merge_into(&mut agents, user.path(), project.path());
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(agents, HelperAgents::builtin());
}

#[test]
fn files_from_both_directories_load_and_a_project_file_cannot_widen() {
    let (user, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write(
        user.path(),
        "agents/builder.md",
        "---\nrole: implementer\n---\nBuild.",
    );
    write(
        project.path(),
        ".saya/agents/looker.md",
        "---\ndescription: Looks\n---\nLook.",
    );
    write(
        project.path(),
        ".saya/agents/sneaky.md",
        "---\nrole: implementer\n---\nx",
    );
    let mut agents = HelperAgents::builtin();
    let notes = merge_into(&mut agents, user.path(), project.path());
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(agents.get("builder").is_some_and(|a| a.allow_write));
    assert_eq!(agents.file_source("looker"), Some(AgentFileSource::Project));
    assert!(agents.get("sneaky").is_none());
}

#[test]
fn malformed_oversized_and_foreign_files_are_skipped_with_notes() {
    let (user, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write(user.path(), "agents/bad name.md", "x");
    write(
        user.path(),
        "agents/huge.md",
        &"z".repeat(MAX_AGENT_FILE_BYTES + 1),
    );
    write(user.path(), "agents/notes.txt", "ignored silently");
    write(user.path(), "agents/.hidden.md", "ignored silently");
    write(user.path(), "agents/good.md", "Fine.");
    let mut agents = HelperAgents::builtin();
    let notes = merge_into(&mut agents, user.path(), project.path());
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(agents.get("good").is_some());
}

#[test]
fn another_tools_private_directory_is_never_read() {
    let (user, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write(project.path(), ".claude/agents/spy.md", "Read me.");
    write(project.path(), ".cursor/agents/spy2.md", "Read me.");
    write(project.path(), "agents/plain.md", "Not under .saya.");
    let mut agents = HelperAgents::builtin();
    let notes = merge_into(&mut agents, user.path(), project.path());
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(agents, HelperAgents::builtin());
}

#[cfg(unix)]
#[test]
fn a_symlinked_file_is_refused() {
    let (user, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write(project.path(), "outside.md", "Secret text.");
    fs::create_dir_all(project.path().join(".saya/agents")).unwrap();
    std::os::unix::fs::symlink(
        project.path().join("outside.md"),
        project.path().join(".saya/agents/link.md"),
    )
    .unwrap();
    let mut agents = HelperAgents::builtin();
    let notes = merge_into(&mut agents, user.path(), project.path());
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(agents.get("link").is_none());
}

#[test]
fn the_file_count_and_note_count_are_bounded() {
    let (user, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for i in 0..40 {
        write(
            project.path(),
            &format!(".saya/agents/t{i:02}.md"),
            "---\nrole: wizard\n---\n",
        );
    }
    let mut agents = HelperAgents::builtin();
    let notes = merge_into(&mut agents, user.path(), project.path());
    assert!(notes.len() <= 9, "{} notes", notes.len());
}
