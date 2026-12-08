//! `saya sessions export <id>` through the real binary: a redacted Markdown
//! transcript at the named path, refused over an existing file unless
//! `--overwrite` is given.
#![cfg(unix)]

#[path = "oneshot_ndjson/support.rs"]
mod support;

use std::path::Path;
use support::{repository, saya, temp_root, text};

const ID: &str = "20260826-143210-9f3a";

fn save_session(root: &Path) {
    std::fs::create_dir_all(root.join("sessions")).unwrap();
    let record = serde_json::json!({
        "version": 2,
        "id": ID,
        "provider": "anthropic",
        "model": "model-one",
        "turns": [{
            "user": "use sk-ant-api03-ABCDEFGHIJKLMNOP0123456789 and password=hunter2hunter2",
            "assistant": "Done.",
            "tools": [{"name": "bounded_sql_query", "status": "ok"}]
        }],
        "direct_commands": 2
    });
    std::fs::write(
        root.join("sessions").join(format!("{ID}.json")),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
}

#[test]
fn export_writes_a_redacted_transcript_and_refuses_to_overwrite() {
    let root = temp_root("export");
    let repo = repository(&root);
    save_session(&root);
    let out = root.join("out.md");
    let target = out.to_str().unwrap();

    let first = saya(
        &root,
        &repo,
        "",
        &["sessions", "export", ID, "--output", target],
    );
    let (stdout, stderr) = text(&first);
    assert_eq!(first.status.code(), Some(0), "{stdout} {stderr}");
    let written = std::fs::read_to_string(&out).unwrap();
    assert!(written.contains("## Turn 1"), "{written}");
    assert!(
        written.contains("2 direct commands not replayed."),
        "{written}"
    );
    assert!(!written.contains("ABCDEFGHIJKLMNOP"), "{written}");
    assert!(!written.contains("hunter2hunter2"), "{written}");

    std::fs::write(&out, "keep").unwrap();
    let again = saya(
        &root,
        &repo,
        "",
        &["sessions", "export", ID, "--output", target],
    );
    assert_eq!(again.status.code(), Some(2), "{:?}", text(&again));
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "keep");

    let forced = saya(
        &root,
        &repo,
        "",
        &["sessions", "export", ID, "--output", target, "--overwrite"],
    );
    assert_eq!(forced.status.code(), Some(0), "{:?}", text(&forced));
    assert!(std::fs::read_to_string(&out).unwrap().contains("## Turn 1"));

    let missing = saya(
        &root,
        &repo,
        "",
        &["sessions", "export", "no-such", "--output", target],
    );
    assert_eq!(missing.status.code(), Some(2), "{:?}", text(&missing));
}
