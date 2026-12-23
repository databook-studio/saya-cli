//! `/<skill> words` through the real binary: the piped session and `-p`.
#![cfg(unix)]

#[path = "headless_session/provider.rs"]
mod provider;
#[path = "oneshot_ndjson/support.rs"]
mod support;

use provider::answering;
use std::path::Path;
use support::{repository, saya, temp_root, text};

fn skill(root: &Path) {
    let dir = root.join("config/saya/skills/deploy");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("SKILL.md"),
        "---\nname: deploy\ndescription: ship it\n---\nSKILL-BODY\n",
    )
    .unwrap();
}

/// Runs `line` as one turn, by `--turn-file` or `-p`; the first request body.
fn run(label: &str, flag: &str, line: &str) -> (std::process::Output, Vec<String>) {
    let root = temp_root(label);
    let repo = repository(&root);
    skill(&root);
    let file = root.join("turn.txt");
    std::fs::write(&file, line).unwrap();
    let task = if flag == "-p" {
        line
    } else {
        file.to_str().unwrap()
    };
    let provider = answering(vec!["done"]);
    let output = saya(&root, &repo, &provider.address, &[flag, task]);
    let bodies = provider.bodies.lock().unwrap().clone();
    let _ = std::fs::remove_dir_all(&root);
    (output, bodies)
}

#[test]
fn a_skill_line_loads_the_skill_on_the_piped_session_and_on_p() {
    for flag in ["--turn-file", "-p"] {
        let (output, bodies) = run("skill", flag, "/deploy to staging");
        let (stdout, stderr) = text(&output);
        assert!(output.status.success(), "{flag}: {stdout} {stderr}");
        let body = bodies.first().expect("the model was asked");
        assert!(body.contains("/deploy to staging"), "{flag}: {body}");
        assert!(body.contains("SKILL-BODY"), "{flag}: {body}");
    }
}

#[test]
fn a_path_message_reaches_the_model_on_the_piped_session() {
    let (output, bodies) = run("path", "--turn-file", "/usr/bin/env what does this do?");
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stdout} {stderr}");
    assert!(bodies[0].contains("/usr/bin/env what does this do?"));
}
