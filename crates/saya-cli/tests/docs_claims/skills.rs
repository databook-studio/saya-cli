//! `docs/capabilities/skills.md` states what `/skills` lists and what the
//! startup says about a skill it skipped. Asserted against the real binary: a
//! user skill and a project skill load, a malformed one is skipped with one
//! line on stderr, and a session with none says where they go and nothing else.

use std::io::Write;
use std::process::Stdio;

use super::support::{Env, env, exit_zero, saya};

/// `/skills` typed into the line loop on a pipe, then `/exit`.
fn skills_turn(dir: &Env) -> std::process::Output {
    let mut child = saya(dir)
        .args([
            "--workspace",
            ".",
            "--mode",
            "read-only",
            "--format",
            "ndjson",
        ])
        .stdin(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    child
        .stdin
        .take()
        .expect("a piped stdin")
        .write_all(b"/skills\n/exit\n")
        .expect("the lines are written");
    child.wait_with_output().expect("the loop ends")
}

fn write(path: &std::path::Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn skills_lists_user_and_project_skills_and_says_what_was_skipped() {
    let dir = env("skills");
    write(
        &dir.root.join("saya/skills/review/SKILL.md"),
        "---\nname: review\ndescription: Review a diff\n---\nBe thorough.\n",
    );
    let project = dir.root.join("project/.saya/skills");
    write(
        &project.join("deploy/SKILL.md"),
        "---\nname: deploy\ndescription: Ship the release\n---\nRun it.\n",
    );
    write(&project.join("broken/SKILL.md"), "no front matter at all\n");
    let output = skills_turn(&dir);
    exit_zero(&output, "the /skills turn");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    for expected in [
        "review",
        "user",
        "Review a diff",
        "deploy",
        "project",
        "Ship the release",
        "Skipped",
    ] {
        assert!(
            stdout.contains(expected),
            "`/skills` states {expected}: {stdout}"
        );
    }
    assert!(
        stderr.contains("skills: 1 skipped; /skills says why"),
        "one startup line: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir.root);
}

#[test]
fn a_session_with_no_skills_says_where_they_go_and_starts_silently() {
    let dir = env("skills-none");
    let output = skills_turn(&dir);
    exit_zero(&output, "the /skills turn");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(stdout.contains("No skills found"), "{stdout}");
    assert!(
        !stderr.contains("skills:"),
        "no startup line without skills: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir.root);
}
