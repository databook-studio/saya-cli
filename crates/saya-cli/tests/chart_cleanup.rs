//! The headless chart boundary — what a piped session can and cannot
//! write.
//!
//! The chart renderer (the operator's `/chart`) writes `saya-chart-*.html`
//! into the temp directory, and the session teardown deletes every chart temp
//! file the session wrote. That sweep cannot be driven from a piped REPL:
//! `/chart` is an interactive-TUI command, and the headless loop answers it
//! with `chart is only available in the interactive TUI` without writing
//! anything. So this run pins the boundary itself — `/chart` is refused
//! headlessly, and the retired `render_chart` model tool is refused as an
//! unknown name (never a denial, never a completion) — and that neither
//! writes a chart temp file. The teardown sweep is covered directly by the
//! unit tests in `chart/cleanup.rs`.
//!
//! The run is isolated (TA-02): the child gets its own temp directory via
//! `TMPDIR` (plus the Windows equivalents `TMP`/`TEMP`), and every scan and
//! clean below is scoped to that private directory — the test never deletes
//! or counts chart files in the shared temp directory another process may be
//! using. To pin that, a foreign `saya-chart-*.html` is planted in the
//! process's real temp directory (what `std::env::temp_dir()` returns here)
//! before the run and must still exist afterwards.

#[path = "support/saya_command.rs"]
mod saya_command;

use std::{
    io::{Read, Write},
    net::TcpListener,
    process::Stdio,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[path = "support/sqlite_fixture.rs"]
mod sqlite_fixture;
#[path = "chart_cleanup/test_support.rs"]
mod test_support;
use test_support::{
    ChildGuard, chart_temp_files_in, clear_chart_temp_files_in, plant_foreign_chart,
    wait_for_chart_validation_failure,
};

#[test]
fn the_retired_render_chart_is_refused_headlessly_and_nothing_is_written() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());

    // Round 1: one render_chart tool call against the test database — the
    // canned hallucination the mock always issues, even for a retired tool.
    // An unknown name fails validation before approval or execution: no
    // denial, no file, no browser.
    let render_call = serde_json::json!({
        "choices": [{"delta": {"tool_calls": [
            {"index": 0, "id": "call_chart", "function": {"name": "render_chart",
                "arguments": serde_json::json!({
                    "sql": "SELECT 'cat' AS label, 7 AS value",
                    "chart_type": "bar"
                }).to_string()}}
        ]}}]
    });
    let tool_calls_body = format!("data: {render_call}\n\ndata: [DONE]\n\n");
    // Round 2: the final answer (no tool calls -> the loop terminates).
    let final_chunk = serde_json::json!({"choices": [{"delta": {"content": "chart done"}}]});
    let final_body = format!("data: {final_chunk}\n\ndata: [DONE]\n\n");
    let handle = thread::spawn(move || {
        for body in [tool_calls_body, final_body] {
            let (mut stream, _) = listener.accept().unwrap();
            // Read the request to completion (bounded by a read timeout, the
            // `active_sigint` mock pattern): responding before the client
            // finishes sending makes the client drop the request, so a single
            // fixed-size read is not enough for these ~10 KiB agent requests.
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut buf = [0_u8; 8192];
            loop {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
            if write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .is_err()
            {
                return;
            }
            let _ = stream.flush();
        }
    });

    let root = std::env::temp_dir().join(format!("saya-cli-chart-cleanup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    // The workspace is a child of the test root, never the root itself: the
    // session's state root (`sessions/`) must sit outside the workspace.
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    // The child's own temp directory, handed to it via TMPDIR: every chart
    // file the session could write lands here, so all scans and cleans below
    // stay inside this test's private directory (TA-02).
    let child_temp = root.join("tmp");
    std::fs::create_dir_all(&child_temp).unwrap();
    let database = root.join("chart.sqlite");
    sqlite_fixture::create(&database, &["CREATE TABLE t (label TEXT, value INTEGER);"]);
    let connections = root.join("connections.toml");
    std::fs::write(
        &connections,
        format!(
            "[profiles.local]\ntype = 'sqlite'\npath = '{}'\nread_only = true\n",
            database.display()
        ),
    )
    .unwrap();

    // A foreign chart planted in the shared temp directory — where another
    // live saya session would write its own charts — must survive the whole
    // run: this test cleans only its private directory.
    let foreign = plant_foreign_chart();

    // Stale leftovers from any earlier crashed run must not mask the verdict;
    // the sweep is scoped to the private directory and never touches the
    // shared temp directory (the planted foreign file above proves it).
    clear_chart_temp_files_in(&child_temp);

    // Piped stdin/stdout makes this the headless (non-TTY) session path, which
    // funnels through the interactive session loop and ends at session teardown.
    let mut command = crate::saya_command::saya();
    command
        .args([
            "--approval-mode",
            "read-only",
            "--allow-data-sharing",
            "--format",
            "ndjson",
            "--connections",
            connections.to_str().unwrap(),
            "--profile",
            "local",
        ])
        .current_dir(&workspace)
        .env("SAYA_CONFIG_HOME", &root)
        .env("SAYA_SESSION_DIR", root.join("sessions"))
        .env("SAYA_STATE_DB", root.join("state.sqlite3"))
        .env("SAYA_PROVIDER", "openai_compatible")
        .env("SAYA_MODEL", "mock-model")
        .env("SAYA_PROVIDER_BASE_URL", format!("{address}/v1"))
        .env("SAYA_API_KEY", "mock-secret")
        // The child's temp directory is private to this run: `TMPDIR` on
        // Unix, `TMP`/`TEMP` as the Windows equivalents.
        .env("TMPDIR", &child_temp)
        .env("TMP", &child_temp)
        .env("TEMP", &child_temp)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut guard = ChildGuard(Some(command.spawn().unwrap()));
    let child = guard.0.as_mut().unwrap();

    // Drain stdout so the child never blocks on a full pipe, accumulating it
    // for the tool-completed wait and for diagnostics on failure.
    let stdout = child.stdout.take().unwrap();
    let accumulated = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&accumulated);
    let pump = thread::spawn(move || {
        let mut reader = stdout;
        let mut chunk = [0_u8; 4096];
        while let Ok(size) = reader.read(&mut chunk) {
            if size == 0 {
                break;
            }
            sink.lock()
                .unwrap()
                .push_str(&String::from_utf8_lossy(&chunk[..size]));
        }
    });
    let stderr = child.stderr.take().unwrap();
    let stderr_accum = Arc::new(Mutex::new(String::new()));
    let stderr_sink = Arc::clone(&stderr_accum);
    let stderr_pump = thread::spawn(move || {
        let mut reader = stderr;
        let mut chunk = [0_u8; 4096];
        while let Ok(size) = reader.read(&mut chunk) {
            if size == 0 {
                break;
            }
            stderr_sink
                .lock()
                .unwrap()
                .push_str(&String::from_utf8_lossy(&chunk[..size]));
        }
    });

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"chart the t table\n")
        .unwrap();
    child.stdin.as_mut().unwrap().flush().unwrap();

    // `render_chart` is retired: it is advertised on no surface, so the
    // request the mock sends names no known tool and fails validation before
    // approval or execution — no denial, no file, no browser. What this
    // end-to-end run pins is that a call to the retired name is refused as
    // unknown (never a denial, never a completion) and writes no chart temp
    // file. Cleanup itself is covered directly by the unit tests in
    // `chart/cleanup.rs`.
    wait_for_chart_validation_failure(&accumulated, &stderr_accum, Duration::from_secs(30));
    let written = chart_temp_files_in(&child_temp);
    assert!(
        written.is_empty(),
        "the retired render_chart must not have written anything; stdout:\n{}",
        accumulated.lock().unwrap()
    );

    // `/chart` is an interactive-TUI command, so the headless loop refuses
    // it: the same refusal, and the same absence of a chart file, that the
    // module doc names as the reason the teardown sweep cannot be driven
    // from here. The line is read after the agent turn above settled.
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"/chart bar\n")
        .unwrap();
    child.stdin.as_mut().unwrap().flush().unwrap();
    child.stdin.as_mut().unwrap().write_all(b"/exit\n").unwrap();
    child.stdin.as_mut().unwrap().flush().unwrap();
    drop(child.stdin.take());

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        assert!(Instant::now() < deadline, "session child did not exit");
        thread::sleep(Duration::from_millis(20));
    }
    let status = guard.0.take().unwrap().wait().unwrap();
    let stderr_text = stderr_accum.lock().unwrap().clone();
    pump.join().unwrap();
    stderr_pump.join().unwrap();
    handle.join().unwrap();
    assert!(
        status.success(),
        "session should exit cleanly, stderr: {stderr_text}"
    );

    // The pinned boundary: a piped session cannot chart at all. This is what
    // makes the teardown assertions below honest — the sweep has nothing of
    // this session's to delete on this path. The refusal is an error event,
    // which the ndjson renderer writes to stderr.
    assert!(
        stderr_accum
            .lock()
            .unwrap()
            .contains("\"message\":\"chart is only available in the interactive TUI\""),
        "the headless loop must refuse /chart rather than chart it; stderr:\n{}",
        stderr_accum.lock().unwrap()
    );

    let remaining = chart_temp_files_in(&child_temp);
    assert!(
        remaining.is_empty(),
        "chart temp files remain after session teardown: {remaining:?}"
    );
    assert!(
        foreign.path.is_file(),
        "the foreign chart planted in the shared temp directory must survive the run: {:?}",
        foreign.path
    );

    let _ = std::fs::remove_dir_all(&root);
    drop(foreign);
}
