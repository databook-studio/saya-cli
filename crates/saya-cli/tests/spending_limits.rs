//! The spending limits through the real binary: several processes spend from
//! one day, a run at the limit pauses with what it made, and goes on once the
//! person raises it.
#![cfg(unix)]

#[path = "spending_limits/provider.rs"]
mod provider;
#[path = "oneshot_ndjson/support.rs"]
mod support;

use provider::{Provider, Say, priced};
use serde_json::{Value, json};
use std::path::Path;
use support::{repository, saya, temp_root, text};

const REACHED: &str = "The spending limit for today ($1.00) is reached";

fn limit(root: &Path, usd: u32) {
    let home = root.join("config/saya");
    std::fs::write(home.join("config.toml"), "[memory]\nmode = 'off'\n").unwrap();
    let limits = format!("[limits]\nday_cost_usd = {usd}\n");
    std::fs::write(home.join("spending.toml"), limits).unwrap();
}

/// One run in a process of its own: its result document and stderr.
fn run(root: &Path, repo: &Path, provider: &Provider, args: &[&str]) -> (Value, String) {
    let mut full = vec!["--format", "json", "--approval-mode", "bypass"];
    full.extend(args);
    let (stdout, stderr) = text(&saya(root, repo, &provider.address, &full));
    let last = stdout.lines().rfind(|line| line.starts_with('{'));
    let result = last.and_then(|line| serde_json::from_str(line).ok());
    let result = result.or_else(|| serde_json::from_str(&stdout).ok());
    (
        result.unwrap_or_else(|| panic!("stdout={stdout} stderr={stderr}")),
        stderr,
    )
}

#[test]
fn processes_spend_from_one_day_and_a_paused_session_goes_on_after_a_raise() {
    let root = temp_root("spend-day");
    let repo = repository(&root);
    limit(&root, 1);
    let provider = priced(|_, _| (Say::Text("done"), 0.6));
    let (first, stderr) = run(&root, &repo, &provider, &["-p", "one"]);
    assert_eq!(first["is_error"], false, "{first} {stderr}");
    // Started below the limit, ended above it: it was paid for, so it finished.
    let (second, stderr) = run(&root, &repo, &provider, &["-p", "two"]);
    assert_eq!(second["is_error"], false, "{second} {stderr}");
    let (third, stderr) = run(&root, &repo, &provider, &["-p", "three"]);
    assert_eq!(provider.asked(), 2, "nothing more is sent");
    assert_eq!(third["subtype"], "error_max_budget_usd", "{third}");
    let said = format!("{third}{stderr}");
    assert!(said.contains(REACHED), "{said}");

    limit(&root, 10);
    let session = third["session_id"].as_str().unwrap();
    let (again, stderr) = run(
        &root,
        &repo,
        &provider,
        &["--resume", session, "-p", "go on"],
    );
    assert_eq!(again["is_error"], false, "{again} {stderr}");
    assert_eq!(provider.asked(), 3);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_run_stopped_in_the_middle_keeps_what_it_wrote() {
    let root = temp_root("spend-files");
    let repo = repository(&root);
    limit(&root, 1);
    let provider = priced(|number, _| {
        let path = format!("made-{number}.txt");
        let call = json!({"path": path, "content": "made\n"});
        (Say::Call("write", call), 0.6)
    });
    let (result, _) = run(&root, &repo, &provider, &["-p", "write files"]);
    assert_eq!(provider.asked(), 2, "{result}");
    assert_eq!(result["subtype"], "error_max_budget_usd", "{result}");
    for made in ["made-0.txt", "made-1.txt"] {
        assert!(repo.join(made).exists(), "{made} is kept");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_job_pauses_at_the_day_limit() {
    let root = temp_root("spend-job");
    let repo = repository(&root);
    limit(&root, 1);
    let provider = priced(|number, _| {
        let call = json!({"path": format!("job-{number}.txt"), "content": "made\n"});
        (Say::Call("write", call), 0.6)
    });
    let args = ["run", "write files", "--allow", "workspace-write"];
    let output = saya(&root, &repo, &provider.address, &args);
    let (stdout, stderr) = text(&output);
    assert_eq!(provider.asked(), 2, "{stdout} {stderr}");
    assert!(repo.join("job-1.txt").exists());
    let listed = saya(
        &root,
        &repo,
        &provider.address,
        &["--format", "json", "job", "list"],
    );
    let (listed, _) = text(&listed);
    assert!(listed.contains("paused"), "{listed}");
    let said = format!("{stdout}{stderr}{listed}");
    assert!(said.contains(REACHED), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}

/// The helper starts just under the limit: its request in flight finishes, its
/// next one does not start, and neither does the root's.
#[test]
fn a_helper_started_just_under_the_limit_stops_with_the_run() {
    let root = temp_root("spend-helper");
    let repo = repository(&root);
    limit(&root, 1);
    let provider = priced(|number, _| match number {
        0 => {
            let task =
                json!({"tasks": [{"description": "read tracked.txt", "subagent_type": "explore"}]});
            (Say::Call("helpers", task), 0.9)
        }
        1 => (Say::Call("read", json!({"path": "tracked.txt"})), 0.2),
        _ => (Say::Text("more"), 0.2),
    });
    let task = "use a helper to read tracked.txt";
    let (result, stderr) = run(&root, &repo, &provider, &["-p", task]);
    assert_eq!(provider.asked(), 2, "{result} {stderr}");
    assert_eq!(result["subtype"], "error_max_budget_usd", "{result}");
    let _ = std::fs::remove_dir_all(&root);
}
