//! A surface's view of the runs a shell holds: which exist, how each stands,
//! and its output read at an offset without taking it from the model. The runs
//! an ended read released stay listed for a while, and the output a view hands
//! out passes the same redaction gate every other captured byte does.

use std::time::{Duration, Instant};

use super::proven_shell;
use crate::runner::{HISTORY_CAP_BYTES, MAX_RECENT_RUNS, RunStatus, ShellCall};

fn background(command: impl Into<String>) -> ShellCall {
    ShellCall::new(command).with_background(true)
}

/// Polls the view until run `id` has ended, or panics after the deadline.
async fn ended(shell: &crate::runner::WorkspaceShell, id: u64) -> crate::runner::RunView {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let view = shell.background_view();
        if let Some(row) = view.into_iter().find(|row| row.id == id)
            && row.status.is_terminal()
        {
            return row;
        }
        assert!(Instant::now() < until, "run {id} did not end in time");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Where the program's own output starts: on some hosts the sandboxed shell
/// writes a line of its own to stderr before the command runs, which is part
/// of what a run wrote and not something a test may count on being absent. The
/// tests print `BEGIN` first and read from just after it.
async fn start_offset(shell: &crate::runner::WorkspaceShell, id: u64) -> u64 {
    let all = shell
        .background_output(id, 0, 4096)
        .expect("the run is known");
    let at = all.text.find("BEGIN\n").expect("the marker was written");
    (at + "BEGIN\n".len()) as u64
}

/// (1) A run is listed with its command, its state and its exit code, and
/// listing it takes nothing from the model's own read.
#[tokio::test]
async fn a_view_lists_a_run_with_its_command_and_exit_code() {
    let Some(proven) = proven_shell("view-list") else {
        return;
    };
    let id = proven
        .shell
        .start_background(background("echo hi; exit 3"))
        .await
        .expect("a background call starts");
    let row = ended(&proven.shell, id).await;
    assert_eq!(row.command, "echo hi; exit 3");
    assert_eq!(row.status, RunStatus::Exited { exit_code: Some(3) });
    assert!(row.started_unix_ms > 1_600_000_000_000, "{row:?}");
    let read = proven
        .shell
        .read_background(id, Duration::ZERO)
        .await
        .expect("the run is still the model's to read");
    assert_eq!(read.stdout.text, "hi\n", "the view took nothing");
}

/// (2) Output is read from an offset: each answer names where the next read
/// starts, and a read at the end is empty.
#[tokio::test]
async fn output_is_read_from_an_offset() {
    let Some(proven) = proven_shell("view-offset") else {
        return;
    };
    let id = proven
        .shell
        .start_background(background("echo BEGIN; echo one; echo two"))
        .await
        .expect("a background call starts");
    ended(&proven.shell, id).await;
    let from = start_offset(&proven.shell, id).await;
    let all = proven
        .shell
        .background_output(id, from, 1024)
        .expect("known");
    assert_eq!(all.text, "one\ntwo\n");
    assert_eq!((all.offset, all.next, all.dropped), (from, from + 8, 0));
    assert_eq!(all.end, from + 8);
    let tail = proven
        .shell
        .background_output(id, from + 4, 1024)
        .expect("known");
    assert_eq!((tail.text.as_str(), tail.next), ("two\n", from + 8));
    let end = proven
        .shell
        .background_output(id, from + 8, 1024)
        .expect("known");
    assert_eq!((end.text.as_str(), end.next), ("", from + 8));
    assert!(end.status.is_terminal());
}

/// (3) A limit cuts at a line, and the next read carries on from there.
#[tokio::test]
async fn a_limit_cuts_at_a_line_and_the_next_read_continues() {
    let Some(proven) = proven_shell("view-limit") else {
        return;
    };
    let id = proven
        .shell
        .start_background(background("echo BEGIN; echo alpha; echo beta; echo gamma"))
        .await
        .expect("a background call starts");
    ended(&proven.shell, id).await;
    let from = start_offset(&proven.shell, id).await;
    let first = proven.shell.background_output(id, from, 14).expect("known");
    assert_eq!(first.text, "alpha\nbeta\n");
    let second = proven
        .shell
        .background_output(id, first.next, 14)
        .expect("known");
    assert_eq!(second.text, "gamma\n");
}

/// (4) A run the model's read released is still listed, with its output.
#[tokio::test]
async fn a_released_run_stays_listed_and_readable() {
    let Some(proven) = proven_shell("view-recent") else {
        return;
    };
    let id = proven
        .shell
        .start_background(background("echo kept"))
        .await
        .expect("a background call starts");
    let read = proven
        .shell
        .read_background(id, Duration::from_secs(8))
        .await
        .expect("known");
    assert!(read.status.is_terminal());
    assert_eq!(proven.shell.background_runs(), 0, "the slot is free");
    let row = ended(&proven.shell, id).await;
    assert_eq!(row.status, RunStatus::Exited { exit_code: Some(0) });
    let out = proven.shell.background_output(id, 0, 4096).expect("known");
    assert!(out.text.ends_with("kept\n"), "{}", out.text);
}

/// (5) Only the most recent ended runs are kept.
#[tokio::test]
async fn only_the_most_recent_ended_runs_are_kept() {
    let Some(proven) = proven_shell("view-cap") else {
        return;
    };
    let mut ids = Vec::new();
    for n in 0..MAX_RECENT_RUNS + 2 {
        let id = proven
            .shell
            .start_background(background(format!("echo run-{n}")))
            .await
            .expect("a background call starts");
        proven
            .shell
            .read_background(id, Duration::from_secs(8))
            .await
            .expect("known");
        ids.push(id);
    }
    let listed: Vec<u64> = proven
        .shell
        .background_view()
        .iter()
        .map(|row| row.id)
        .collect();
    assert_eq!(listed.len(), MAX_RECENT_RUNS, "{listed:?}");
    assert!(!listed.contains(&ids[0]) && listed.contains(&ids[ids.len() - 1]));
    assert!(proven.shell.background_output(ids[0], 0, 8).is_none());
}

/// (6) Stopping a run kills it and it is listed as killed.
#[tokio::test]
async fn stopping_a_run_kills_it() {
    let Some(proven) = proven_shell("view-stop") else {
        return;
    };
    let id = proven
        .shell
        .start_background(background("sleep 30"))
        .await
        .expect("a background call starts");
    assert_eq!(proven.shell.background_view()[0].status, RunStatus::Running);
    assert_eq!(proven.shell.stop_background(id), Some(RunStatus::Killed));
    let row = ended(&proven.shell, id).await;
    assert_eq!(row.status, RunStatus::Killed);
    assert_eq!(proven.shell.stop_background(9_999), None);
}

/// (7) What a view hands out is redacted like every other captured byte.
#[tokio::test]
async fn output_is_redacted() {
    let Some(proven) = proven_shell("view-redact") else {
        return;
    };
    let id = proven
        .shell
        .start_background(background("echo password=hunter2-very-secret"))
        .await
        .expect("a background call starts");
    ended(&proven.shell, id).await;
    let out = proven.shell.background_output(id, 0, 1024).expect("known");
    assert!(!out.text.contains("hunter2"), "{}", out.text);
}

/// (8) The kept output is bounded: past the cap the oldest lines are gone, the
/// answer says how many bytes, and offsets stay absolute.
#[tokio::test]
async fn the_kept_output_is_bounded_and_offsets_stay_absolute() {
    let Some(proven) = proven_shell("view-bound") else {
        return;
    };
    let id = proven
        .shell
        .start_background(background("seq 1 90000"))
        .await
        .expect("a background call starts");
    ended(&proven.shell, id).await;
    let total: u64 = (1..=90_000u64)
        .map(|n| n.to_string().len() as u64 + 1)
        .sum();
    let out = proven.shell.background_output(id, 0, 1024).expect("known");
    // The shell may add a line of its own on stderr (see `start_offset`).
    assert!(
        (total..total + 256).contains(&out.end),
        "the end offset counts every byte written: {} against {total}",
        out.end
    );
    let total = out.end;
    assert!(out.dropped > 0 && out.dropped <= total - HISTORY_CAP_BYTES as u64 + 8 * 1024);
    assert_eq!(
        out.offset, out.dropped,
        "the read starts where the log does"
    );
    assert!(
        out.text
            .lines()
            .next()
            .is_some_and(|line| line.parse::<u32>().is_ok()),
        "the first kept line is whole: {:?}",
        &out.text[..out.text.len().min(20)]
    );
    let last = proven
        .shell
        .background_output(id, total - 16, 1024)
        .expect("known");
    assert!(last.text.ends_with("90000\n"), "{}", last.text);
}

/// (9) A foreground call that outlived its timeout keeps what it wrote before
/// the move and what it writes after: nothing lost, nothing twice.
#[tokio::test]
async fn a_moved_run_keeps_its_output_from_the_first_byte() {
    let Some(proven) = proven_shell("view-moved") else {
        return;
    };
    let shell = proven.shell.with_timeout_detach(true);
    let outcome = shell
        .run(
            ShellCall::new("echo BEGIN; echo before; sleep 1; echo after; sleep 20")
                .with_timeout(Duration::from_millis(400)),
        )
        .await
        .expect("the shell must run");
    let id = outcome.moved_to_background.expect("the run moved");
    let until = Instant::now() + Duration::from_secs(10);
    let text = loop {
        let out = shell.background_output(id, 0, 4096).expect("known");
        if out.text.contains("after\n") {
            break out.text;
        }
        assert!(Instant::now() < until, "the later output never arrived");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(text.matches("before\n").count(), 1, "{text}");
    assert_eq!(text.matches("after\n").count(), 1, "{text}");
    assert!(text.find("before").unwrap() < text.find("after").unwrap());
    assert_eq!(shell.stop_background(id), Some(RunStatus::Killed));
}
