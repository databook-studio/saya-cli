use super::*;

/// Property 1 (completion half): a `write` completion names the
/// file it wrote.
#[tokio::test]
async fn workspace_write_completion_names_the_file_it_wrote() {
    let arguments = serde_json::json!({"path": "notes.md", "content": "hi"});
    let events = run_one(
        workspace_write_tool(),
        arguments,
        &OkExecutor {
            result: serde_json::json!({"path": "notes.md", "bytes_written": 2}),
        },
    )
    .await;
    let summary = completed_summary(&events).expect("a ToolCompleted was emitted");
    assert_eq!(
        summary, "notes.md written",
        "write completion must name the file: got \"{summary}\""
    );
}

/// Property 2 (completion half): a `run_command` completion names the
/// program and its outcome.
#[tokio::test]
async fn run_command_completion_names_the_program_and_its_outcome() {
    let arguments = serde_json::json!({"program": "pytest", "args": ["-q"]});
    let events = run_one(
        run_command_tool(),
        arguments,
        &OkExecutor {
            result: serde_json::json!({"program": "pytest", "exit_code": 1}),
        },
    )
    .await;
    let summary = completed_summary(&events).expect("a ToolCompleted was emitted");
    assert_eq!(
        summary, "pytest exited 1",
        "run_command completion must name the program and outcome: got \"{summary}\""
    );
}

/// A `skill` completion names the skill it loaded, or the file it read from it.
#[tokio::test]
async fn skill_completion_names_the_skill_and_the_file() {
    for (arguments, expected) in [
        (
            serde_json::json!({"name": "release-notes"}),
            "release-notes skill loaded",
        ),
        (
            serde_json::json!({"name": "release-notes", "file": "style.md"}),
            "style.md read from release-notes skill",
        ),
    ] {
        let events = run_one(
            skill_tool(),
            arguments,
            &OkExecutor {
                result: serde_json::json!({"skill": "release-notes"}),
            },
        )
        .await;
        let summary = completed_summary(&events).expect("a ToolCompleted was emitted");
        assert_eq!(summary, expected);
    }
}

/// A model-supplied skill or file name is echoed bounded: a long one cannot
/// grow the transcript line without limit.
#[tokio::test]
async fn skill_completion_bounds_what_it_echoes() {
    let long = "x".repeat(500);
    let events = run_one(
        skill_tool(),
        serde_json::json!({"name": long}),
        &OkExecutor {
            result: serde_json::json!({}),
        },
    )
    .await;
    let summary = completed_summary(&events).expect("a ToolCompleted was emitted");
    assert!(summary.len() < 120, "{summary}");
    assert!(summary.starts_with("xxx"), "{summary}");
    assert!(summary.ends_with("skill loaded"), "{summary}");
}

/// A `helpers` completion says whether the helper ran to its end or was
/// started in the background, and names the agent when the result does.
#[tokio::test]
async fn helpers_completion_follows_the_call() {
    for (arguments, result, expected) in [
        (
            serde_json::json!({"background": true}),
            serde_json::json!({"agent": "helper-2", "status": "started", "background": true}),
            "helper-2 started in background",
        ),
        (
            serde_json::json!({"background": true}),
            serde_json::json!({"status": "started"}),
            "helper started in background",
        ),
        (
            serde_json::json!({}),
            serde_json::json!([{"agent": "helper-1"}]),
            "helper finished",
        ),
        (
            serde_json::json!({}),
            serde_json::json!([{"agent": "a"}, {"agent": "b"}, {"agent": "c"}]),
            "3 helpers finished",
        ),
        (
            serde_json::json!({}),
            serde_json::json!([{"agent": "a", "outcome": "completed"}]),
            "helper finished",
        ),
        (
            serde_json::json!({}),
            serde_json::json!([{"agent": "a", "outcome": "failed", "failure_class": "cost"}]),
            "helper failed to finish: a spending limit stopped it",
        ),
        (
            serde_json::json!({}),
            serde_json::json!([{"agent": "a", "outcome": "cancelled"}]),
            "helper failed to finish: it was stopped",
        ),
        (
            serde_json::json!({}),
            serde_json::json!([{"agent": "a", "outcome": "failed"}]),
            "helper failed to finish",
        ),
        (
            serde_json::json!({}),
            serde_json::json!({"ok": true}),
            "helper finished",
        ),
    ] {
        let events = run_one(helpers_tool(), arguments, &OkExecutor { result }).await;
        assert_eq!(completed_summary(&events), Some(expected));
    }
}
