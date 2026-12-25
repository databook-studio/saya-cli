//! One in-place session's journey through the REAL binary, cross-platform:
//! edit a file whose lines end in CRLF, run a command, hand a piece to a
//! helper, then list and restore the job's checkpoints with `job rewind`.
//!
//! The provider is scripted (no paid calls). The binary is not `cfg(unix)`,
//! so the `windows session journey` CI job runs the very same rows on
//! Windows that macOS and Linux run here; the platform differences (the
//! command's spelling, path separators, CRLF bytes) are stated inline.

#[path = "support/saya_command.rs"]
mod saya_command;

#[path = "job_apply_e2e/diagnostics.rs"]
#[allow(dead_code)]
mod diagnostics;
#[path = "job_apply_e2e/provider.rs"]
mod provider;
#[path = "job_apply_e2e/support.rs"]
#[allow(dead_code)]
mod support;

use std::{path::Path, process::Output};

use provider::{Round, digest_from, scripted};
use support::{child_path, git, git_executable, inherit_windows_system_env, temp_root};

const BEFORE: &[u8] = b"pub fn add(a: i32, b: i32) -> i32 {\r\n    a - b\r\n}\r\n";
const AFTER: &[u8] = b"pub fn add(a: i32, b: i32) -> i32 {\r\n    a + b\r\n}\r\n";

fn saya(root: &Path, repo: &Path, provider: &str, args: &[&str]) -> Output {
    let path = child_path(&git_executable());
    let mut command = crate::saya_command::saya();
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
    command
        .stdin(std::process::Stdio::null())
        .output()
        .expect("saya starts")
}

fn text(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The command, in the platform shell's spelling: it proves the edit and
/// leaves a marker file that a rewind must not touch.
fn check_command() -> &'static str {
    if cfg!(windows) {
        "findstr /C:\"a + b\" src\\lib.rs >nul && echo ok>check.txt"
    } else {
        "grep -q \"a + b\" src/lib.rs && printf ok > check.txt"
    }
}

/// A command result: the envelope carries its document as a JSON string.
fn result_document(stdout: &str) -> serde_json::Value {
    let envelope: serde_json::Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|_| panic!("the envelope is JSON: {stdout}"));
    let message = envelope["message"]
        .as_str()
        .unwrap_or_else(|| panic!("the envelope carries a result message: {stdout}"));
    serde_json::from_str(message).unwrap_or_else(|_| panic!("the result is JSON: {message}"))
}

#[test]
fn an_in_place_session_edits_runs_delegates_and_rewinds() {
    let root = temp_root("journey");
    let repo = root.join("repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::create_dir_all(root.join("home")).unwrap();
    git(&repo, &["init", "--quiet"]);
    std::fs::write(repo.join("src/lib.rs"), BEFORE).unwrap();
    git(
        &repo,
        &["-c", "core.autocrlf=false", "add", "--", "src/lib.rs"],
    );
    git(&repo, &["commit", "--quiet", "-m", "baseline"]);

    let (provider, bodies) = scripted(vec![
        Box::new(|_| Round::Tool {
            name: "read",
            arguments: serde_json::json!({"path": "src/lib.rs"}),
        }),
        Box::new(|request| Round::Tool {
            name: "edit",
            arguments: serde_json::json!({
                "path": "src/lib.rs",
                "old_text": "a - b",
                "new_text": "a + b",
                "expected_digest": digest_from(request),
            }),
        }),
        Box::new(|_| Round::Tool {
            name: "shell",
            arguments: serde_json::json!({
                "command": check_command(),
                "description": "run the check",
                "sandbox": false,
            }),
        }),
        Box::new(|_| Round::Tool {
            name: "helpers",
            arguments: serde_json::json!({
                "description": "write the helper note",
                "prompt": "write for child-a",
                "subagent_type": "general",
                "agent_id": "child-a",
            }),
        }),
        Box::new(|_| Round::Tool {
            name: "write",
            arguments: serde_json::json!({"path": "helper.txt", "content": "from the helper\n"}),
        }),
        Box::new(|_| Round::Text("the helper is done")),
        Box::new(|_| Round::Text("edited, checked and delegated")),
    ]);

    let started = saya(
        &root,
        &repo,
        &provider,
        &[
            "--format",
            "ndjson",
            "--approval-mode",
            "bypass",
            "start",
            "journey",
            "fix add, check it, and delegate a note",
            "--write",
            ".",
            "--approve",
            "--in-place",
        ],
    );
    let (stdout, stderr) = text(&started);
    assert!(
        started.status.success(),
        "the session completes: stdout={stdout} stderr={stderr}\n{}\nlast request: {:?}",
        diagnostics::dump(&root),
        bodies.lock().unwrap().last()
    );
    let outcome = result_document(&stdout);
    assert_eq!(outcome["root_mode"], "in_place", "{outcome}");
    assert_eq!(outcome["outcome"]["state"], "completed", "{outcome}");

    assert_eq!(
        std::fs::read(repo.join("src/lib.rs")).unwrap(),
        AFTER,
        "the edit changed the line and kept every CRLF"
    );
    assert!(
        repo.join("check.txt").is_file(),
        "the command ran in the folder"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("helper.txt")).unwrap(),
        "from the helper\n",
        "the helper wrote in the session's own folder"
    );

    let listed = saya(
        &root,
        &repo,
        &provider,
        &["--format", "json", "job", "rewind", "journey"],
    );
    let (list_out, list_err) = text(&listed);
    assert!(
        listed.status.success(),
        "the checkpoints list: {list_out} {list_err}"
    );
    let listing = result_document(&list_out);
    let checkpoints = listing["checkpoints"]
        .as_array()
        .expect("a checkpoint list");
    assert!(
        !checkpoints.is_empty(),
        "the edit left a checkpoint: {listing}"
    );
    let first = checkpoints[0]["turn"]
        .as_u64()
        .expect("a turn number")
        .to_string();

    let rewound = saya(
        &root,
        &repo,
        &provider,
        &[
            "--format", "json", "job", "rewind", "journey", "--to", &first, "--force",
        ],
    );
    let (rewind_out, rewind_err) = text(&rewound);
    assert!(
        rewound.status.success(),
        "the rewind runs: {rewind_out} {rewind_err}"
    );
    let report = result_document(&rewind_out);
    assert_eq!(
        report["turn"].as_u64().map(|t| t.to_string()),
        Some(first),
        "{report}"
    );

    // Rewinding to the first checkpoint removes the helper's note and keeps
    // the edit's bytes — CRLF included. A rewind restores file content the
    // file tools wrote, never a command's effect: the marker stays.
    assert!(
        !repo.join("helper.txt").exists(),
        "the helper's note was rewound: {report}"
    );
    assert!(
        repo.join("check.txt").is_file(),
        "a command's effect is not rewound: {report}"
    );
    assert_eq!(
        report["removed_paths"], 1,
        "only the note was removed: {report}"
    );
    assert_eq!(
        std::fs::read(repo.join("src/lib.rs")).unwrap(),
        AFTER,
        "the edited file is at its checkpoint, byte for byte"
    );

    let _ = std::fs::remove_dir_all(&root);
}
