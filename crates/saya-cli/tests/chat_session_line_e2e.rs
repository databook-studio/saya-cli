//! The line front's end-to-end rows on the REAL `saya` binary, cross-platform.
//!
//! A pipe on stdin (no TTY) selects the line REPL, so nothing here needs a PTY,
//! a signal, or a shell: the child is spawned by
//! `harness::spawn_child_with_config_extra`, the provider is the scripted mock,
//! and every path is a `Path`/`PathBuf`. The binary comes from
//! `env!("CARGO_BIN_EXE_saya")`, the fixture from `tempfile`.
//!
//! Three facts:
//!
//! 1. a database question answers, and its rows came from the SQLite fixture
//!    through the read-only tool path — the `Using read-only tool:` line, the
//!    SQL it names, and the tool result the model was handed;
//! 2. a question whose turn outruns `[limits.database]` stops with the shared
//!    budget sentence, said once, and is not reported as a cancel;
//! 3. stdin EOF ends the front with exit code 0 — no Ctrl-C, no Ctrl-Break.
//!
//! This binary is not `cfg(unix)`, and the `windows job e2e` CI job runs it.

#[path = "chat_session_line_e2e/support.rs"]
mod support;

use std::time::Duration;

use support::{
    ANSWER, BUDGET_SENTENCE, QUESTION, SUM_SQL, ScriptStep, as_args, config, database_args,
    database_call, server, spawn_child_with_config_extra, sqlite_profile, stale_profile, stderr_of,
    stdout_of, tool_results, wait_for_stream, wait_for_stream_timeout,
};

#[test]
fn a_database_question_answers_from_the_read_only_query_path() {
    let dir = tempfile::tempdir().unwrap();
    let connections = sqlite_profile(dir.path());
    let mut mock = server(vec![
        database_call(),
        ScriptStep::ToolCall {
            name: "bounded_sql_query".into(),
            arguments: serde_json::json!({"sql": SUM_SQL}),
        },
        ScriptStep::Natural,
    ]);
    let args = database_args(&connections);
    let mut child =
        spawn_child_with_config_extra(&mock.address, &config(60), "line-e2e-db", &as_args(&args));
    child.send(QUESTION);
    wait_for_stream(&child.stdout_buf, ANSWER.as_bytes(), "the answer");
    let stdout = stdout_of(&child);
    child.send(b"/exit\n");
    child.finish();
    mock.join();

    assert!(
        stdout.contains(ANSWER),
        "the database question was answered through the session: {stdout}"
    );
    assert!(
        stdout.contains("Using read-only tool: bounded_sql_query"),
        "the query ran on the read-only tool path: {stdout}"
    );
    assert!(
        stdout.contains(SUM_SQL),
        "the line named the SQL it ran: {stdout}"
    );
    let results = tool_results(&mock);
    assert!(
        results
            .iter()
            .any(|content| content.contains("30") && !content.contains("\"error\"")),
        "the query's own result (10 + 20) came back without an error: {results:?}"
    );
}

#[test]
fn a_turn_that_outruns_the_database_budget_stops_with_the_budget_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let connections = sqlite_profile(dir.path());
    let mut mock = server(vec![
        // The turn's own first database use, then a request the source holds
        // past the armed ceiling: the deadline ends the turn, not a reply.
        database_call(),
        ScriptStep::DelayedNatural {
            delay: Duration::from_secs(15),
        },
        ScriptStep::Natural,
    ]);
    let args = database_args(&connections);
    let mut child = spawn_child_with_config_extra(
        &mock.address,
        &config(8),
        "line-e2e-budget",
        &as_args(&args),
    );
    child.send(QUESTION);
    wait_for_stream_timeout(
        &child.stderr_buf,
        BUDGET_SENTENCE,
        "the budget sentence",
        Duration::from_secs(40),
    );
    let stderr = stderr_of(&child);
    child.send(b"/exit\n");
    child.finish();
    mock.join();

    assert_eq!(
        stderr
            .lines()
            .filter(|line| line.contains("the run stopped on its"))
            .count(),
        1,
        "the sentence is said once: {stderr}"
    );
    assert!(
        !stderr.contains("Request cancelled."),
        "a budget stop is not a cancel: {stderr}"
    );
}

/// The session's run is composed and opened **before the first line is sent**:
/// send only starts the turn. The composition's own line — the profile it could
/// not open — is said while the operator is still at the first prompt, so it is
/// on the child's stream with no message written to its stdin. Composing on the
/// first message again puts that line behind the message, and this row fails.
#[test]
fn the_run_is_composed_before_the_first_line_is_sent() {
    let dir = tempfile::tempdir().unwrap();
    let connections = stale_profile(dir.path());
    let mut mock = server(vec![ScriptStep::Natural]);
    let args = database_args(&connections);
    let mut child = spawn_child_with_config_extra(
        &mock.address,
        &config(60),
        "line-e2e-prepared",
        &as_args(&args),
    );
    // Nothing has been written to the child's stdin: the run is already
    // composed, and its answer about the profile it could not open is already
    // said.
    wait_for_stream_timeout(
        &child.stderr_buf,
        b"cannot open profile 'local'",
        "the composition's notice, said before the first line",
        Duration::from_secs(20),
    );
    assert_eq!(
        mock.requests.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "composing the run asks the provider nothing: the first request is the first turn's"
    );
    // The first line is a turn of that run, answered on the provider the
    // composition already built.
    child.send(QUESTION);
    wait_for_stream(&child.stdout_buf, ANSWER.as_bytes(), "the answer");
    let stderr = stderr_of(&child);
    child.send(b"/exit\n");
    child.finish();
    mock.join();

    assert_eq!(
        stderr
            .lines()
            .filter(|line| line.contains("cannot open profile 'local'"))
            .count(),
        1,
        "the composition says it once, before the turn: {stderr}"
    );
}

#[test]
fn stdin_eof_ends_the_line_front_with_exit_code_zero() {
    let mut mock = server(vec![ScriptStep::Natural]);
    let mut child = spawn_child_with_config_extra(&mock.address, &config(60), "line-e2e-eof", &[]);
    child.send(QUESTION);
    wait_for_stream(&child.stdout_buf, ANSWER.as_bytes(), "the answer");
    // Nothing asks the front to quit: the closed pipe is the whole exit path.
    child.close_stdin();
    let status = child.exit();
    mock.join();

    assert_eq!(
        status.code(),
        Some(0),
        "a closed stdin ends the front cleanly, with no interrupt signal: {status:?}"
    );
}

/// A fresh session has no saved record to resume, so it never says a record
/// "carries no run link": that sentence is for resuming an old record only.
#[test]
fn a_fresh_piped_session_does_not_claim_a_record_lacks_a_run_link() {
    let mut mock = server(vec![ScriptStep::Natural]);
    let mut child =
        spawn_child_with_config_extra(&mock.address, &config(60), "line-e2e-fresh", &[]);
    child.send(QUESTION);
    wait_for_stream(&child.stdout_buf, ANSWER.as_bytes(), "the answer");
    let (stdout, stderr) = (stdout_of(&child), stderr_of(&child));
    child.close_stdin();
    child.exit();
    mock.join();

    for stream in [&stdout, &stderr] {
        assert!(
            !stream.contains("no run link"),
            "a fresh session has no record to resume: {stream}"
        );
    }
}
