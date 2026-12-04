//! Shared plumbing for the job-path end-to-end tests: the real binary run in
//! an isolated home, and the scripted rounds every path drives.

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

use crate::{
    provider::{Round, RoundFn, digest_from},
    support::{child_path, git, git_executable, inherit_windows_system_env, temp_root},
};

pub const AFTER: &str = "pub fn add(a: i32, b: i32) -> i32 { a + b }\n";
pub const BEFORE: &str = "pub fn add(a: i32, b: i32) -> i32 { a - b }\n";

/// A repository with one committed file, and the state root beside it.
pub fn fixture(name: &str) -> (PathBuf, PathBuf) {
    let root = temp_root(name);
    let repo = root.join("repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::create_dir_all(root.join("home")).unwrap();
    git(&repo, &["init", "--quiet"]);
    std::fs::write(repo.join("src/lib.rs"), BEFORE).unwrap();
    git(&repo, &["add", "--", "src/lib.rs"]);
    git(&repo, &["commit", "--quiet", "-m", "baseline"]);
    (root, repo)
}

/// The real binary, ready to run in `repo` with all state under `root`.
pub fn command(root: &Path, repo: &Path, provider: &str, args: &[&str]) -> Command {
    let path = child_path(&git_executable());
    let mut command = Command::new(env!("CARGO_BIN_EXE_saya"));
    command
        .args(args)
        .current_dir(repo)
        .env_clear()
        .env("PATH", path)
        .env("HOME", root.join("home"))
        .env("USERPROFILE", root.join("home"))
        .env("SAYA_CONFIG_HOME", root.join("config"))
        .env("SAYA_SESSION_DIR", root.join("sessions"))
        .env("SAYA_STATE_DB", root.join("state/saya/state.sqlite3"))
        .env("SAYA_PROVIDER", "openai_compatible")
        .env("SAYA_MODEL", "mock-model")
        .env("SAYA_PROVIDER_BASE_URL", format!("{provider}/v1"))
        .env("SAYA_API_KEY", "mock-secret");
    inherit_windows_system_env(&mut command);
    command.stdin(std::process::Stdio::null());
    command
}

/// Runs the real binary to completion.
pub fn saya(root: &Path, repo: &Path, provider: &str, args: &[&str]) -> Output {
    command(root, repo, provider, args)
        .output()
        .expect("saya starts")
}

/// A command's stdout and stderr as text.
pub fn text(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// A result document: the envelope carries it as a JSON string.
pub fn result_document(stdout: &str) -> serde_json::Value {
    let envelope: serde_json::Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|_| panic!("the envelope is JSON: {stdout}"));
    let message = envelope["message"]
        .as_str()
        .unwrap_or_else(|| panic!("the envelope carries a result message: {stdout}"));
    serde_json::from_str(message).unwrap_or_else(|_| panic!("the result is JSON: {message}"))
}

/// The edit, in the platform shell's spelling, plus a marker command.
pub fn check_command() -> &'static str {
    if cfg!(windows) {
        "findstr /C:\"a + b\" src\\lib.rs >nul && echo ok>check.txt"
    } else {
        "grep -q \"a + b\" src/lib.rs && printf ok > check.txt"
    }
}

/// Read, edit, check, one helper that writes a note, then a final answer.
pub fn edit_check_delegate(answer: &'static str) -> Vec<RoundFn> {
    vec![
        Box::new(|_| Round::Tool {
            name: "read",
            arguments: serde_json::json!({"path": "src/lib.rs"}),
        }),
        Box::new(|request| Round::Tool {
            name: "edit",
            arguments: serde_json::json!({
                "path": "src/lib.rs", "old_text": "a - b", "new_text": "a + b",
                "expected_digest": digest_from(request),
            }),
        }),
        Box::new(|_| Round::Tool {
            name: "shell",
            arguments: serde_json::json!({
                "command": check_command(), "description": "run the check", "sandbox": false,
            }),
        }),
        Box::new(|_| Round::Tool {
            name: "helpers",
            arguments: serde_json::json!({
                "description": "write the helper note", "prompt": "write for child-a",
                "subagent_type": "general", "agent_id": "child-a",
            }),
        }),
        Box::new(|_| Round::Tool {
            name: "write",
            arguments: serde_json::json!({"path": "helper.txt", "content": "from the helper\n"}),
        }),
        Box::new(|_| Round::Text("the helper is done")),
        Box::new(move |_| Round::Text(answer)),
    ]
}

/// Starts an in-place job to completion and returns its result document.
pub fn start_in_place(
    root: &Path,
    repo: &Path,
    provider: &str,
    id: &str,
    task: &str,
) -> serde_json::Value {
    let started = saya(
        root,
        repo,
        provider,
        &[
            "--format",
            "ndjson",
            "--approval-mode",
            "bypass",
            "start",
            id,
            task,
            "--write",
            ".",
            "--approve",
            "--in-place",
        ],
    );
    let (stdout, stderr) = text(&started);
    assert!(
        started.status.success(),
        "the job completes: stdout={stdout} stderr={stderr}\n{}",
        crate::diagnostics::dump(root)
    );
    result_document(&stdout)
}

/// One job verb as JSON; the document, after asserting it succeeded.
pub fn job_json(root: &Path, repo: &Path, provider: &str, args: &[&str]) -> serde_json::Value {
    let mut full = vec!["--format", "json"];
    full.extend(args);
    let output = saya(root, repo, provider, &full);
    let (stdout, stderr) = text(&output);
    assert!(
        output.status.success(),
        "{args:?} succeeds: stdout={stdout} stderr={stderr}"
    );
    result_document(&stdout)
}
