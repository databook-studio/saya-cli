//! The check runner over a host-only shell: argv arrives as argv, the run is
//! bounded in time and bytes, secrets never reach the report, and a refused
//! shape never spawns.

use std::time::Duration;

use super::{CheckSpec, run_check};
use crate::runner::{HostPolicy, WorkspaceShell};

struct Scratch(std::path::PathBuf);

impl Scratch {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn shell(host: HostPolicy) -> (Scratch, WorkspaceShell) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("saya-check-{}-{id}", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    let shell = WorkspaceShell::host_only(path.clone(), host).unwrap();
    (Scratch(path), shell)
}

fn spec(program: &str, args: &[&str], timeout: Duration, cap: usize) -> CheckSpec {
    let args = args.iter().map(|arg| (*arg).to_owned()).collect();
    CheckSpec::new(program, args, timeout, cap).unwrap()
}

const SECS: Duration = Duration::from_secs(20);

#[tokio::test]
async fn every_argument_arrives_as_exactly_one_argv_element() {
    let (dir, shell) = shell(HostPolicy::default());
    let args = [
        "%s|",
        "a b",
        "$(touch pwned)",
        "x;touch pwned",
        "it's",
        "`id`",
        "a\nb",
    ];
    let report = run_check(&shell, &spec("printf", &args, SECS, 4096))
        .await
        .unwrap();
    assert_eq!(report.exit_code, Some(0));
    assert_eq!(
        report.output,
        "a b|$(touch pwned)|x;touch pwned|it's|`id`|a\nb|"
    );
    assert!(
        !dir.path().join("pwned").exists(),
        "no argument was interpreted"
    );
}

#[tokio::test]
async fn a_failing_check_reports_its_exit_code_and_output() {
    let (_dir, shell) = shell(HostPolicy::default());
    let args = ["-c", "echo broken >&2; exit 3"];
    let report = run_check(&shell, &spec("sh", &args, SECS, 4096))
        .await
        .unwrap();
    assert_eq!(report.exit_code, Some(3));
    assert!(!report.passed() && report.output.contains("broken"));
}

#[tokio::test]
async fn output_over_the_cap_keeps_the_tail_and_stays_inside_the_cap() {
    let (_dir, shell) = shell(HostPolicy::default());
    let script = "i=0; while [ $i -lt 5000 ]; do echo line$i; i=$((i+1)); done";
    let report = run_check(&shell, &spec("sh", &["-c", script], SECS, 512))
        .await
        .unwrap();
    assert!(report.output.len() <= 512, "{} bytes", report.output.len());
    assert!(report.output.contains("line4999"), "{}", report.output);
    assert!(!report.output.contains("line0\n"));
    assert!(report.elided_bytes > 0);
}

#[tokio::test]
async fn a_timeout_kills_the_whole_process_tree() {
    let (dir, shell) = shell(HostPolicy::default());
    let pidfile = dir.path().join("pid");
    let script = format!("sleep 60 & echo $! > '{}'; wait", pidfile.display());
    let started = std::time::Instant::now();
    let check = spec("sh", &["-c", &script], Duration::from_millis(700), 4096);
    let report = run_check(&shell, &check).await.unwrap();
    assert!(report.timed_out && !report.passed());
    assert!(started.elapsed() < Duration::from_secs(15));
    let pid: i32 = std::fs::read_to_string(&pidfile)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let mut gone = false;
    for _ in 0..50 {
        // SAFETY: signal 0 only probes for the process's existence.
        if unsafe { libc::kill(pid, 0) } != 0 {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(gone, "the grandchild must not outlive the check");
}

#[tokio::test]
async fn cancellation_ends_the_check_and_says_so() {
    let (_dir, shell) = shell(HostPolicy::default());
    let token = saya_agent::CancellationToken::new();
    let shell = shell.with_cancellation(token.clone());
    let canceller = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        token.cancel();
    });
    let report = run_check(&shell, &spec("sleep", &["60"], SECS, 4096))
        .await
        .unwrap();
    canceller.await.unwrap();
    assert!(report.cancelled && !report.passed());
}

#[tokio::test]
async fn secret_values_and_credential_shapes_are_redacted() {
    let host = HostPolicy {
        remove_env: Vec::new(),
        secret_values: vec!["bare-secret-value-1234".into()],
    };
    let (_dir, shell) = shell(host);
    let args = ["%s %s", "bare-secret-value-1234", "password=hunter2hunter2"];
    let report = run_check(&shell, &spec("printf", &args, SECS, 4096))
        .await
        .unwrap();
    assert!(
        !report.output.contains("bare-secret-value-1234"),
        "{}",
        report.output
    );
    assert!(
        !report.output.contains("hunter2hunter2"),
        "{}",
        report.output
    );
}

#[tokio::test]
async fn removed_environment_names_do_not_reach_the_check() {
    let host = HostPolicy {
        remove_env: vec!["HOME".into()],
        secret_values: Vec::new(),
    };
    let (_dir, shell) = shell(host);
    let report = run_check(&shell, &spec("printenv", &["HOME"], SECS, 4096))
        .await
        .unwrap();
    assert!(report.output.trim().is_empty() && !report.passed());
}

#[tokio::test]
async fn the_check_runs_on_the_host_lane_in_the_workspace_root() {
    let (dir, shell) = shell(HostPolicy::default());
    let report = run_check(&shell, &spec("pwd", &[], SECS, 4096))
        .await
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    assert_eq!(report.output.trim(), root.to_string_lossy());
}

#[test]
fn unprovable_shapes_never_build_a_spec() {
    let ok = Duration::from_secs(1);
    for program in ["", "../cargo", "a/b", "..", "ca rgo", "-x\0"] {
        assert!(
            CheckSpec::new(program, Vec::new(), ok, 4096).is_err(),
            "{program:?}"
        );
    }
    assert!(CheckSpec::new("cargo", vec!["a\0b".into()], ok, 4096).is_err());
    assert!(CheckSpec::new("cargo", vec!["x".repeat(70_000)], ok, 4096).is_err());
    assert!(CheckSpec::new("cargo", Vec::new(), Duration::ZERO, 4096).is_err());
    assert!(CheckSpec::new("cargo", Vec::new(), Duration::from_secs(301), 4096).is_err());
    assert!(CheckSpec::new("cargo", Vec::new(), ok, 10).is_err());
}

#[test]
fn the_command_line_quotes_every_argument() {
    let check = spec("cargo", &["check", "it's $HOME"], SECS, 4096);
    assert_eq!(check.command_line(), r"cargo check 'it'\''s $HOME'");
}

#[tokio::test]
async fn a_shell_that_would_detach_on_timeout_is_refused_before_spawning() {
    let (dir, shell) = shell(HostPolicy::default());
    let shell = shell.with_timeout_detach(true);
    let marker = dir.path().join("ran");
    let args = ["-c", &format!("touch '{}'", marker.display())];
    let result = run_check(&shell, &spec("sh", &args, SECS, 4096)).await;
    assert!(result.is_err());
    assert!(!marker.exists());
}
