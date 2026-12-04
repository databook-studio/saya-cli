//! A job that is running right now: it holds its folder, a second start is
//! refused with one message, and a cancel stops it and frees the folder.

use std::{sync::mpsc, time::Duration};

use crate::{
    harness::{command, fixture, job_json, saya, text},
    provider::{Round, RoundFn, scripted},
};

const WAIT: Duration = Duration::from_secs(60);

fn start_args<'a>(id: &'a str, task: &'a str) -> Vec<&'a str> {
    vec![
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
    ]
}

#[test]
fn a_live_job_holds_its_folder_until_a_cancel_stops_it() {
    let (root, repo) = fixture("live");
    let (arrived_tx, arrived_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let hold: RoundFn = Box::new(move |_| {
        arrived_tx.send(()).ok();
        let _ = release_rx.recv_timeout(WAIT);
        Round::Text("too late")
    });
    let (provider, _) = scripted(vec![hold]);
    let child = command(&root, &repo, &provider, &start_args("live", "wait here"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("the live job starts");
    arrived_rx
        .recv_timeout(WAIT)
        .expect("the live job reached its model request");

    let (idle, _) = scripted(vec![]);
    let second = saya(&root, &repo, &idle, &start_args("other", "second job"));
    let (_, refusal) = text(&second);
    assert!(!second.status.success(), "{refusal}");
    assert!(
        refusal.contains("another job is already running in this folder"),
        "the second start is refused: {refusal}"
    );

    let cancelled = job_json(&root, &repo, &idle, &["job", "cancel", "live"]);
    assert_eq!(cancelled["cancel_requested"], true, "{cancelled}");
    let ended = child.wait_with_output().expect("the cancelled job exits");
    release_tx.send(()).ok();
    let (_, stderr) = text(&ended);
    assert!(!ended.status.success(), "a cancelled job is not a success");
    assert!(stderr.contains("cancelled"), "the exit names it: {stderr}");
    let shown = job_json(&root, &repo, &idle, &["job", "show", "live"]);
    assert_eq!(shown["state"], "cancelled", "{shown}");

    // The folder is free again once the cancelled job has ended.
    let (finish, _) = scripted(vec![Box::new(|_| Round::Text("all done"))]);
    let third = saya(&root, &repo, &finish, &start_args("again", "now it runs"));
    let (out, err) = text(&third);
    assert!(
        third.status.success(),
        "the lease was released: {out} {err}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_job_started_in_a_session_runs_beside_it_and_is_listed_there() {
    use std::io::{BufRead, BufReader, Write};

    let (root, repo) = fixture("session");
    let (provider, _) = scripted(crate::harness::edit_check_delegate("job done"));
    let mut child = command(&root, &repo, &provider, &["--approval-mode", "bypass"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("the session starts");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (lines_tx, lines_rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            lines_tx.send(line).ok();
        }
    });
    stdin
        .write_all(b"/start --id s1 fix add, check it, and delegate a note\n")
        .unwrap();
    // The job's result is the first line that names the job and its state.
    let mut finished = false;
    while let Ok(line) = lines_rx.recv_timeout(WAIT) {
        if line.contains("\"job_id\":\"s1\"") && line.contains("\"state\":\"completed\"") {
            finished = true;
            break;
        }
    }
    assert!(finished, "the session reports the job completed");
    stdin.write_all(b"/job list\n/exit\n").unwrap();
    drop(stdin);
    let listing: Vec<String> = lines_rx.iter().collect();
    let output = child.wait_with_output().expect("the session ends");
    assert!(output.status.success(), "the session exits cleanly");
    assert!(
        listing
            .iter()
            .any(|line| line.contains("\"job_id\":\"s1\"")),
        "the session lists the job it started: {listing:?}"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("src/lib.rs")).unwrap(),
        crate::harness::AFTER,
        "the job edited the session's own folder"
    );
    let _ = std::fs::remove_dir_all(&root);
}
