//! `_saya/jobs/list`, `_saya/jobs/output` and `_saya/jobs/stop`: the commands a
//! session started in the background, what they wrote, and the way to end one.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

/// Prints a line and exits 3, in the workspace shell's own syntax: `cmd.exe`
/// on Windows has no `;` separator.
const EXIT_THREE: &str = if cfg!(windows) {
    "echo job-output& exit 3"
} else {
    "echo job-output; exit 3"
};

fn background(command: &'static str) -> Reply {
    Reply::Call {
        name: "shell",
        arguments: json!({"command": command, "run_in_background": true}),
    }
}

async fn start(client: &mut Client, id: &str) {
    client.policy.push_back(Perm::Select("allow_once"));
    let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
    client.call("session/prompt", params).await;
}

async fn list(client: &mut Client, id: &str) -> Vec<Value> {
    let answer = client
        .call("_saya/jobs/list", json!({"sessionId": id}))
        .await;
    answer["result"]["jobs"].as_array().unwrap().clone()
}

/// Lists until the first job is no longer running.
async fn until_ended(client: &mut Client, id: &str) -> Vec<Value> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let jobs = list(client, id).await;
        if jobs.first().is_some_and(|job| job["status"] != "running") {
            return jobs;
        }
        assert!(Instant::now() < until, "the job did not end: {jobs:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_session_that_started_nothing_lists_nothing() {
    let rig = Rig::new("jobs-none", vec![]);
    let (_, jobs) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        list(client, &id).await
    })
    .await;
    assert!(jobs.is_empty(), "{jobs:?}");
}

#[tokio::test]
async fn a_finished_job_is_listed_with_its_exit_code_and_readable_from_an_offset() {
    let script = vec![background(EXIT_THREE), Reply::Text("started it")];
    let rig = Rig::new("jobs-list", script);
    let (_, (jobs, output, again)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        start(client, &id).await;
        let jobs = until_ended(client, &id).await;
        let job = jobs[0]["id"].clone();
        let output = client
            .call("_saya/jobs/output", json!({"jobId": job, "offset": 0}))
            .await;
        let next = output["result"]["nextOffset"].clone();
        let again = client
            .call("_saya/jobs/output", json!({"jobId": job, "offset": next}))
            .await;
        (jobs, output, again)
    })
    .await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["command"], EXIT_THREE);
    assert_eq!(jobs[0]["status"], "exited");
    assert_eq!(jobs[0]["exitCode"], 3);
    assert!(
        jobs[0]["startedAt"]
            .as_str()
            .is_some_and(|at| at.ends_with('Z')),
        "{jobs:?}"
    );
    let result = &output["result"];
    assert!(
        result["text"].as_str().unwrap().contains("job-output"),
        "{output}"
    );
    assert_eq!(result["status"], "exited");
    assert_eq!(result["exitCode"], 3);
    assert_eq!(result["droppedBytes"], 0);
    assert_eq!(result["nextOffset"], result["totalBytes"]);
    assert_eq!(again["result"]["text"], "", "{again}");
    assert_eq!(again["result"]["nextOffset"], result["nextOffset"]);
}

#[tokio::test]
async fn a_running_job_can_be_stopped() {
    let rig = Rig::new(
        "jobs-stop",
        vec![background("sleep 30"), Reply::Text("started it")],
    );
    let (_, (running, stopped, ended, after, stopped_again)) =
        run(rig.settings("coding"), async |client| {
            let id = open(client, &rig).await;
            // The turn waits for the job it started, so it is still running.
            client.policy.push_back(Perm::Select("allow_once"));
            let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
            let turn = client.begin("session/prompt", params).await;
            let running = loop {
                let jobs = list(client, &id).await;
                if !jobs.is_empty() {
                    break jobs;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            };
            let params = json!({"jobId": running[0]["id"]});
            let stopped = client.call("_saya/jobs/stop", params.clone()).await;
            let ended = client.finish(turn).await;
            let after = list(client, &id).await;
            let stopped_again = client.call("_saya/jobs/stop", params).await;
            (running, stopped, ended, after, stopped_again)
        })
        .await;
    assert_eq!(running[0]["status"], "running", "{running:?}");
    assert!(running[0].get("exitCode").is_none());
    assert_eq!(stopped["result"], json!({"status": "killed"}), "{stopped}");
    assert_eq!(ended["result"]["stopReason"], "end_turn", "{ended}");
    assert_eq!(after[0]["status"], "killed", "{after:?}");
    assert_eq!(stopped_again["result"], json!({"status": "killed"}));
}

/// A long-running job command unique to this run, so no other process matches
/// the probe: `sleep` on unix, `ping` (a real process under `cmd.exe`) on Windows.
fn long_job(unique: u32) -> String {
    if cfg!(windows) {
        format!("ping -n 31{unique} 127.0.0.1 > NUL")
    } else {
        format!("sleep 31.{unique:05}")
    }
}

/// Whether the process `long_job(unique)` started is alive.
fn alive(unique: u32) -> bool {
    if cfg!(windows) {
        // The regex's `[1]` keeps the probe's own command line from matching it.
        let probe = format!(
            "if (Get-CimInstance Win32_Process -Filter \"Name='ping.exe'\" | \
             Where-Object {{ $_.CommandLine -match '-n 3[1]{unique} ' }}) {{ exit 0 }} else {{ exit 1 }}"
        );
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &probe])
            .status()
            .is_ok_and(|status| status.success())
    } else {
        std::process::Command::new("pgrep")
            .args(["-f", &format!("sleep 31.{unique:05}")])
            .output()
            .is_ok_and(|out| !out.stdout.is_empty())
    }
}

#[tokio::test]
async fn closing_the_session_ends_its_jobs() {
    let unique = std::process::id();
    let command: &'static str = Box::leak(long_job(unique).into_boxed_str());
    let rig = Rig::new(
        "jobs-close",
        vec![background(command), Reply::Text("started it")],
    );
    let (_, (was_alive, closed)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.policy.push_back(Perm::Select("allow_once"));
        let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
        let turn = client.begin("session/prompt", params).await;
        while list(client, &id).await.is_empty() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let until = Instant::now() + Duration::from_secs(5);
        while !alive(unique) && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let was_alive = alive(unique);
        let closed = client.call("session/close", json!({"sessionId": id})).await;
        client.finish(turn).await;
        (was_alive, closed)
    })
    .await;
    assert!(was_alive, "the job was running");
    assert!(closed["result"].is_object(), "{closed}");
    let until = Instant::now() + Duration::from_secs(10);
    while alive(unique) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!alive(unique), "the job outlived its session");
}

#[tokio::test]
async fn bad_requests_are_refused() {
    let rig = Rig::new(
        "jobs-bad",
        vec![background("echo hi"), Reply::Text("started it")],
    );
    let (_, answers) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        start(client, &id).await;
        let jobs = until_ended(client, &id).await;
        let job = jobs[0]["id"].clone();
        vec![
            client
                .call("_saya/jobs/list", json!({"sessionId": "ghost"}))
                .await,
            client.call("_saya/jobs/output", json!({})).await,
            client
                .call("_saya/jobs/output", json!({"jobId": "nonsense"}))
                .await,
            client
                .call("_saya/jobs/output", json!({"jobId": format!("{id}:999")}))
                .await,
            client
                .call("_saya/jobs/output", json!({"jobId": "ghost:1"}))
                .await,
            client
                .call("_saya/jobs/output", json!({"jobId": job, "limit": 65_537}))
                .await,
            client
                .call("_saya/jobs/output", json!({"jobId": job, "limit": 0}))
                .await,
            client
                .call("_saya/jobs/output", json!({"jobId": job, "offset": -1}))
                .await,
            client
                .call("_saya/jobs/stop", json!({"jobId": "nonsense"}))
                .await,
        ]
    })
    .await;
    let codes: Vec<i64> = answers
        .iter()
        .map(|answer| answer["error"]["code"].as_i64().unwrap_or(0))
        .collect();
    assert_eq!(
        codes,
        [
            -32002, -32602, -32602, -32602, -32002, -32602, -32602, -32602, -32602
        ],
        "{answers:?}"
    );
}

#[tokio::test]
async fn the_capability_is_advertised() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["jobs"];
    assert_eq!(caps["maxOutputBytes"], 65_536, "{answer}");
    assert_eq!(caps["maxJobs"], 12, "{answer}");
}
